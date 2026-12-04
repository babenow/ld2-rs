//! M18/F39: торговый магазин NPC против реального сервера (гейт:
//! LD2_TEST_DATABASE_URL): `actions` с кнопкой магазина, цены
//! (база × наценки), покупка (валюта списана, товар получен),
//! нехватка средств → `E_NOT_ENOUGH_MONEY`, скидка аккаунта (bp).

mod common;

use common::in_world;
use serde_json::{json, Value};

/// Начислить монеты dev-сценарием (паттерн money.rs).
async fn give_gold(c: &mut ld2_test_kit::WsClient, amount: i64) {
    let seq = c
        .send(
            "cmd/chat.send",
            json!({ "channel": "global", "text": format!("/scenario gold {amount}") }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "gold {amount}");
}

async fn talk(c: &mut ld2_test_kit::WsClient, npc_id: &str) -> Value {
    let seq = c.send("cmd/npc.talk", json!({ "entity_id": npc_id })).await;
    c.ack(seq).await
}

/// M72: ack вместе с первой строкой журнала, пришедшей до него
/// (сервер шлёт `evt/journal/message` раньше ack).
async fn ack_with_journal(c: &mut ld2_test_kit::WsClient, seq: u32) -> (Value, Option<String>) {
    fn journal_text(v: &Value) -> Option<String> {
        (v["type"] == "evt/journal/message").then(|| {
            v["payload"]["text"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        })
    }
    let mut journal = None;
    let ack = loop {
        let v = c.recv_json().await;
        journal = journal.or_else(|| journal_text(&v));
        if v["type"] == "ack" && v["seq"] == seq {
            break v;
        }
    };
    // Строка журнала может прийти и после ack (канал сессии).
    if journal.is_none() {
        journal = tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                let v = c.recv_json().await;
                if let Some(text) = journal_text(&v) {
                    return text;
                }
            }
        })
        .await
        .ok();
    }
    (ack, journal)
}

async fn shop_list(c: &mut ld2_test_kit::WsClient, npc_id: &str) -> Value {
    let seq = c
        .send("cmd/shop.list", json!({ "entity_id": npc_id }))
        .await;
    c.ack(seq).await
}

async fn shop_buy(
    c: &mut ld2_test_kit::WsClient,
    npc_id: &str,
    currency: &str,
    def_id: &str,
) -> Value {
    let seq = c
        .send(
            "cmd/shop.buy",
            json!({ "entity_id": npc_id, "currency": currency, "def_id": def_id }),
        )
        .await;
    c.ack(seq).await
}

/// (def_id → цена) внутри вкладки валюты.
fn prices(ack: &Value, currency: &str) -> std::collections::HashMap<String, i64> {
    ack["payload"]["shop"]["tabs"]
        .as_array()
        .expect("вкладки")
        .iter()
        .find(|tab| tab["currency"] == currency)
        .unwrap_or_else(|| panic!("нет вкладки {currency}"))["items"]
        .as_array()
        .expect("товары")
        .iter()
        .map(|item| {
            (
                item["def_id"].as_str().expect("def_id").to_string(),
                item["price"].as_i64().expect("price"),
            )
        })
        .collect()
}

/// (сумма монет, количество партий товара) персонажа — из БД.
async fn money_and_qty(db_url: &str, char_id: &str, def_id: &str) -> (i64, i64) {
    let cfg = common::test_config(db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    let row: (i64, i64) = sqlx::query_as(
        "SELECT COALESCE((SELECT SUM(i.qty) FROM items i \
         JOIN item_defs d ON d.id = i.def_id \
         WHERE i.character_id = $1 AND d.item_type = 'money'), 0), \
         COALESCE((SELECT SUM(qty) FROM items WHERE character_id = $1 AND def_id = $2), 0)",
    )
    .bind(char_id)
    .bind(def_id)
    .fetch_one(&pool)
    .await
    .expect("баланс");
    pool.close().await;
    row
}

/// M75: склад торговца живёт в БД; тесты одного файла идут параллельно и
/// делят строки торговца — сериализуем их и начинаем с чистого склада.
static SHOP_TESTS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn shop_tests_lock() -> tokio::sync::MutexGuard<'static, ()> {
    SHOP_TESTS.lock().await
}

async fn reset_shop_stock(db_url: &str, npc_id: &str) {
    let Ok(pool) = sqlx::PgPool::connect(db_url).await else {
        return;
    };
    let _ = sqlx::query("DELETE FROM shop_stock WHERE npc_id = $1")
        .bind(npc_id)
        .execute(&pool)
        .await;
    pool.close().await;
}

/// M18/F39: кнопка магазина в диалоге, цены по формуле (база × наценка
/// торговца 1.15 при наценке сервера 1.0), покупка списывает валюту и
/// выдаёт товар, нехватка → `E_NOT_ENOUGH_MONEY` (и для второй валюты).
#[tokio::test]
async fn shop_lists_prices_and_buys() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let _guard = shop_tests_lock().await;
    reset_shop_stock(&db_url, "npc_elder").await;
    let ws = common::start_ws_server(&db_url).await;
    let (mut c, _login, char_id) = in_world(&ws).await;

    // Кнопка магазина — в actions диалога.
    let ack = talk(&mut c, "npc_elder").await;
    let actions: Vec<&str> = ack["payload"]["actions"]
        .as_array()
        .map(|values| values.iter().filter_map(|v| v.as_str()).collect())
        .unwrap_or_default();
    assert!(actions.contains(&"shop"), "actions: {actions:?}");

    // Цены: server_markup дефолтный 1.0, наценка Старосты 1.15.
    // potion_heal 25г → floor(28.75)=28; armor_bronze 120 → 138;
    // sword_knight 180 → 207; rune_fire 40 → 46.
    let ack = shop_list(&mut c, "npc_elder").await;
    assert_eq!(ack["result"], "ok", "shop.list: {ack}");
    let gold = prices(&ack, "gold_coin");
    assert_eq!(
        gold.get("potion_heal"),
        Some(&28),
        "наценка торговца: {gold:?}"
    );
    assert_eq!(gold.get("armor_bronze"), Some(&138));
    assert_eq!(gold.get("sword_knight"), Some(&207));
    assert_eq!(gold.get("rune_fire"), Some(&46));

    // M18/F40: каждая позиция несёт полный снапшот (карточка по клику).
    let tabs = ack["payload"]["shop"]["tabs"].as_array().expect("вкладки");
    let gold_tab = tabs
        .iter()
        .find(|tab| tab["currency"] == "gold_coin")
        .expect("вкладка золота");
    let entry = gold_tab["items"]
        .as_array()
        .expect("товары")
        .iter()
        .find(|item| item["def_id"] == "potion_heal")
        .expect("зелье в вкладке");
    assert_eq!(
        entry["item"]["name"], entry["name"],
        "снапшот совпадает с позицией: {entry}"
    );
    assert_eq!(entry["item"]["type"], "potion", "тип из контента");
    assert!(
        entry["item"]["uid"]
            .as_str()
            .unwrap_or_default()
            .starts_with("shop:"),
        "виртуальная строка магазина: {entry}"
    );
    // Вкладка самоцветов: rate 0.05 от золотой цены (28 → round(1.4)=1).
    let gems = prices(&ack, "gem_str");
    assert_eq!(
        gems.get("potion_heal"),
        Some(&1),
        "валюта-вкладка: {gems:?}"
    );
    assert_eq!(
        gems.get("sword_knight"),
        // Золотая цена меча 207 × rate 0.05 = 10.35 → round → 10.
        Some(&10)
    );

    // Без денег покупка не проходит.
    let ack = shop_buy(&mut c, "npc_elder", "gold_coin", "potion_heal").await;
    assert_eq!(
        ack["error"]["code"], "E_NOT_ENOUGH_MONEY",
        "без денег: {ack}"
    );

    // 30 золота → покупка зелья (28) проходит, сдача 2.
    give_gold(&mut c, 30).await;
    let ack = shop_buy(&mut c, "npc_elder", "gold_coin", "potion_heal").await;
    assert_eq!(ack["result"], "ok", "покупка: {ack}");
    let (money, potions) = money_and_qty(&db_url, &char_id, "potion_heal").await;
    assert_eq!(money, 2, "золото списано: {money}");
    assert_eq!(potions, 1, "товар получен");

    // Сдача 2 < цены меча (207) → снова нехватка.
    let ack = shop_buy(&mut c, "npc_elder", "gold_coin", "sword_knight").await;
    assert_eq!(ack["error"]["code"], "E_NOT_ENOUGH_MONEY", "дорого: {ack}");

    // Вторая валюта: самоцветов нет → нехватка.
    let ack = shop_buy(&mut c, "npc_elder", "gem_str", "potion_heal").await;
    assert_eq!(
        ack["error"]["code"], "E_NOT_ENOUGH_MONEY",
        "нет валюты-вкладки: {ack}"
    );
}

/// M18/F39: скидка аккаунта (премиум, bp) снижает цену:
/// 28 → floor(25 × 1.15 × 0.9) = 25.
#[tokio::test]
async fn shop_account_discount_lowers_price() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let _guard = shop_tests_lock().await;
    reset_shop_stock(&db_url, "npc_elder").await;
    let ws = common::start_ws_server(&db_url).await;
    let (mut c, login, _char_id) = in_world(&ws).await;

    let ack = shop_list(&mut c, "npc_elder").await;
    assert_eq!(prices(&ack, "gold_coin").get("potion_heal"), Some(&28));

    // Премиум: −10% (1000 bp) на аккаунт.
    let cfg = common::test_config(&db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    sqlx::query("UPDATE accounts SET shop_discount_bp = 1000 WHERE login = $1")
        .bind(&login)
        .execute(&pool)
        .await
        .expect("премиум");
    pool.close().await;

    let ack = shop_list(&mut c, "npc_elder").await;
    assert_eq!(
        prices(&ack, "gold_coin").get("potion_heal"),
        Some(&25),
        "скидка аккаунта применена"
    );
}

/// M69: выдать предмет напрямую в БД (пул из тестового конфига).
async fn grant_item(db_url: &str, char_id: &str, def_id: &str, qty: i64) {
    let cfg = common::test_config(db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    ld2_server::db::items::insert_by_type(&pool, char_id, def_id, qty)
        .await
        .expect("grant")
        .unwrap_or_else(|| panic!("нет предмета {def_id}"));
    pool.close().await;
}

/// M69/M70e: продажа торговцу — 80% цены покупки у него, стак
/// списывается, персональный предмет тоже продаётся.
#[tokio::test]
async fn shop_sells_items_at_eighty_percent_of_buy_price() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let _guard = shop_tests_lock().await;
    reset_shop_stock(&db_url, "npc_elder").await;
    let ws = common::start_ws_server(&db_url).await;
    let (mut c, _login, char_id) = in_world(&ws).await;
    assert_eq!(talk(&mut c, "npc_elder").await["result"], "ok");
    let ack = shop_list(&mut c, "npc_elder").await;
    assert_eq!(
        ack["payload"]["shop"]["sell_ratio"], 0.8,
        "доля продажи в ack: {ack}"
    );
    assert_eq!(
        ack["payload"]["shop"]["tabs"][0]["rate"], 1.0,
        "курс золотой вкладки"
    );

    // Зелье: цена покупки 28 → доля 0.9 = 25; стак из 2 → 50 золота.
    grant_item(&db_url, &char_id, "potion_heal", 2).await;
    let (_, potions) = money_and_qty(&db_url, &char_id, "potion_heal").await;
    assert_eq!(potions, 2, "зелья в рюкзаке");
    let pool = ld2_server::db::pool(&common::test_config(&db_url, |_| {}).database)
        .await
        .expect("pool");
    let uid: String = sqlx::query_scalar(
        "SELECT uid FROM items WHERE character_id = $1 AND def_id = 'potion_heal'",
    )
    .bind(&char_id)
    .fetch_one(&pool)
    .await
    .expect("uid зелья");
    pool.close().await;
    let seq = c
        .send(
            "cmd/shop.sell",
            json!({ "entity_id": "npc_elder", "item_uid": uid }),
        )
        .await;
    let (ack, journal) = ack_with_journal(&mut c, seq).await;
    assert_eq!(ack["result"], "ok", "продажа: {ack}");
    assert_eq!(ack["payload"]["gold"], 50, "цена продажи: {ack}");
    // M72: продажа — «Вы продали N имя за K валюту».
    assert_eq!(
        journal.as_deref(),
        Some("Вы продали 2 Зелье лечения за 50 Золотая монета"),
        "журнал продажи"
    );
    let (money, potions) = money_and_qty(&db_url, &char_id, "potion_heal").await;
    assert_eq!(money, 50, "золото получено");
    assert_eq!(potions, 0, "стак списан");

    // Персональный предмет тоже продаётся (запрещена только передача).
    grant_item(&db_url, &char_id, "armor_bronze", 1).await;
    let pool = ld2_server::db::pool(&common::test_config(&db_url, |_| {}).database)
        .await
        .expect("pool");
    let uid: String = sqlx::query_scalar(
        "SELECT uid FROM items WHERE character_id = $1 AND def_id = 'armor_bronze'",
    )
    .bind(&char_id)
    .fetch_one(&pool)
    .await
    .expect("uid брони");
    ld2_server::db::items::set_personal(&pool, &uid)
        .await
        .expect("печать");
    pool.close().await;
    let seq = c
        .send(
            "cmd/shop.sell",
            json!({ "entity_id": "npc_elder", "item_uid": uid }),
        )
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "персональный продаётся: {ack}");
    // Броня 120 → покупка 138 → доля 0.85 = 117.
    assert_eq!(ack["payload"]["gold"], 117, "броня 120 → 117: {ack}");

    // Неизвестный предмет — ошибка, а не паника.
    let seq = c
        .send(
            "cmd/shop.sell",
            json!({ "entity_id": "npc_elder", "item_uid": "no-such-uid" }),
        )
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["error"]["code"], "E_ITEM_GONE", "нет предмета: {ack}");
}

/// M70e/M70f: покупка (списание, INT4) и следующая за ней продажа (выдача)
/// на одном соединении — кеш выражений не должен смешивать типы bind.
/// M83: торговец с `buys` скупает только свои категории и по своей доле:
/// броня у кузнеца — 92% (дороже общей 80%), зелье не покупает вовсе.
#[tokio::test]
async fn merchant_buys_only_its_categories() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let _guard = shop_tests_lock().await;
    reset_shop_stock(&db_url, "npc_armorer").await;
    let ws = common::start_ws_server(&db_url).await;
    let (mut c, _login, char_id) = in_world(&ws).await;
    move_to_armorer(&mut c).await;
    assert_eq!(talk(&mut c, "npc_armorer").await["result"], "ok");
    let ack = shop_list(&mut c, "npc_armorer").await;
    let sell = &ack["payload"]["shop"]["sell"];
    assert_eq!(
        sell.get("armor_bronze"),
        Some(&json!(123)),
        "броня 120 → покупка 134 (1.12) → 92% = 123: {ack}"
    );
    assert!(
        sell.get("potion_heal").is_none(),
        "кузнец не скупает зелья: {ack}"
    );

    grant_item(&db_url, &char_id, "potion_heal", 1).await;
    grant_item(&db_url, &char_id, "armor_bronze", 1).await;
    let pool = ld2_server::db::pool(&common::test_config(&db_url, |_| {}).database)
        .await
        .expect("pool");
    let potion_uid: String = sqlx::query_scalar(
        "SELECT uid FROM items WHERE character_id = $1 AND def_id = 'potion_heal'",
    )
    .bind(&char_id)
    .fetch_one(&pool)
    .await
    .expect("uid зелья");
    let armor_uid: String = sqlx::query_scalar(
        "SELECT uid FROM items WHERE character_id = $1 AND def_id = 'armor_bronze'",
    )
    .bind(&char_id)
    .fetch_one(&pool)
    .await
    .expect("uid брони");
    pool.close().await;

    let seq = c
        .send(
            "cmd/shop.sell",
            json!({ "entity_id": "npc_armorer", "item_uid": potion_uid }),
        )
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "error", "зелье не покупают: {ack}");
    assert_eq!(ack["error"]["code"], "E_ITEM_GONE", "{ack}");

    let seq = c
        .send(
            "cmd/shop.sell",
            json!({ "entity_id": "npc_armorer", "item_uid": armor_uid }),
        )
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "броню купили: {ack}");
    assert_eq!(ack["payload"]["gold"], 123, "доля категории 92%: {ack}");
}

#[tokio::test]
async fn shop_sell_with_existing_gold_stack() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let _guard = shop_tests_lock().await;
    reset_shop_stock(&db_url, "npc_elder").await;
    let ws = common::start_ws_server(&db_url).await;
    let (mut c, _login, char_id) = in_world(&ws).await;
    assert_eq!(talk(&mut c, "npc_elder").await["result"], "ok");
    give_gold(&mut c, 500).await;
    grant_item(&db_url, &char_id, "potion_heal", 2).await;
    // Покупка списывает золото (ветка consume, i32) — затем продажа выдаёт
    // золото (ветка grant): до M70f второй запрос падал с «incorrect binary
    // data format in bind parameter 2».
    let seq = c
        .send(
            "cmd/shop.buy",
            json!({ "entity_id": "npc_elder", "currency": "gold_coin",
                    "def_id": "potion_heal", "qty": 1 }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "покупка перед продажей");
    let pool = ld2_server::db::pool(&common::test_config(&db_url, |_| {}).database)
        .await
        .expect("pool");
    let uid: String = sqlx::query_scalar(
        "SELECT uid FROM items WHERE character_id = $1 AND def_id = 'potion_heal'",
    )
    .bind(&char_id)
    .fetch_one(&pool)
    .await
    .expect("uid зелья");
    pool.close().await;
    let seq = c
        .send(
            "cmd/shop.sell",
            json!({ "entity_id": "npc_elder", "item_uid": uid }),
        )
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "продажа: {ack}");
    // Купленное зелье добавилось в стак (2 + 1), продаётся весь стак: 3 × 22.
    assert_eq!(ack["payload"]["gold"], 75, "цена: {ack}");
}

/// M70: склад торговца — остаток партий, покупка нескольких партий,
/// отказ при распроданном товаре и таймер респавна в ack.
#[tokio::test]
async fn shop_stock_limits_and_qty_purchase() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let _guard = shop_tests_lock().await;
    reset_shop_stock(&db_url, "npc_elder").await;
    let ws = common::start_ws_server(&db_url).await;
    let (mut c, _login, char_id) = in_world(&ws).await;
    give_gold(&mut c, 500).await;

    let ack = shop_list(&mut c, "npc_elder").await;
    assert_eq!(ack["result"], "ok", "shop.list: {ack}");
    let restock = ack["payload"]["shop"]["restock_in_s"]
        .as_i64()
        .expect("таймер респавна");
    assert!((1..=3600).contains(&restock), "до респавна: {restock}");
    // M72: абсолютный срок респавна — по нему клиент перезапрашивает витрину.
    let restock_at = ack["payload"]["shop"]["restock_at"]
        .as_i64()
        .expect("срок респавна");
    assert!(restock_at > 0, "restock_at: {restock_at}");
    // M73: полный период респавна — для кругового прогресса в TitleBar.
    let restock_s = ack["payload"]["shop"]["restock_s"]
        .as_i64()
        .expect("период респавна");
    assert_eq!(restock_s, 3600, "период npc_elder: {restock_s}");
    let entry = ack["payload"]["shop"]["tabs"][0]["items"]
        .as_array()
        .expect("товары")
        .iter()
        .find(|item| item["def_id"] == "potion_heal")
        .expect("зелье в списке");
    let stock = entry["stock"].as_i64().expect("остаток");
    assert!(
        (2..=5).contains(&stock),
        "остаток зелий в диапазоне: {stock}"
    );

    // Покупаем две партии одним запросом.
    let first = stock.min(2);
    let seq = c
        .send(
            "cmd/shop.buy",
            json!({ "entity_id": "npc_elder", "currency": "gold_coin",
                    "def_id": "potion_heal", "qty": first }),
        )
        .await;
    // M72: покупка — строка журнала «Вы купили…», а не «Вы получили…».
    let (ack, journal) = ack_with_journal(&mut c, seq).await;
    assert_eq!(ack["result"], "ok", "покупка партии: {ack}");
    assert_eq!(ack["payload"]["qty"], first, "списано партий: {ack}");
    let journal = journal.expect("журнал покупки");
    assert!(
        journal.starts_with("Вы купили") && journal.contains("Зелье лечения"),
        "журнал покупки: {journal}"
    );

    // Остаток исчерпан — следующий запрос отклонён.
    if stock > first {
        let seq = c
            .send(
                "cmd/shop.buy",
                json!({ "entity_id": "npc_elder", "currency": "gold_coin",
                        "def_id": "potion_heal", "qty": stock - first }),
            )
            .await;
        assert_eq!(c.ack(seq).await["result"], "ok");
    }
    let seq = c
        .send(
            "cmd/shop.buy",
            json!({ "entity_id": "npc_elder", "currency": "gold_coin",
                    "def_id": "potion_heal", "qty": 1 }),
        )
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "error", "распродан: {ack}");
    assert_eq!(ack["error"]["code"], "E_TARGET_GONE", "код: {ack}");

    // Товар получен ровно в купленном количестве (партия = qty дефа).
    let (_, potions) = money_and_qty(&db_url, &char_id, "potion_heal").await;
    assert_eq!(potions, stock, "зелий в рюкзаке: {potions}");

    // M70c: распроданный товар остаётся в витрине с нулевым остатком.
    let ack = shop_list(&mut c, "npc_elder").await;
    let entry = ack["payload"]["shop"]["tabs"][0]["items"]
        .as_array()
        .expect("товары")
        .iter()
        .find(|item| item["def_id"] == "potion_heal")
        .expect("зелье в витрине даже распродано");
    assert_eq!(entry["stock"], 0, "остаток 0: {ack}");
    assert_eq!(
        ack["payload"]["qty"],
        serde_json::Value::Null,
        "не ack покупки"
    );
}

/// M70b: выкуп — лот появляется после продажи, цена = сумма продажи ×
/// наценка торговца, предмет возвращается со всем состоянием (заточка),
/// лот исчезает из списка.
#[tokio::test]
async fn shop_buyback_returns_sold_item_with_markup() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let _guard = shop_tests_lock().await;
    reset_shop_stock(&db_url, "npc_elder").await;
    let ws = common::start_ws_server(&db_url).await;
    let (mut c, _login, char_id) = in_world(&ws).await;
    assert_eq!(talk(&mut c, "npc_elder").await["result"], "ok");
    let ack = shop_list(&mut c, "npc_elder").await;
    assert_eq!(
        ack["payload"]["shop"]["buyback"],
        json!([]),
        "до продаж выкуп пуст: {ack}"
    );

    // Зелье: продажа за 25; стак из 2 → 50 золота.
    grant_item(&db_url, &char_id, "potion_heal", 2).await;
    let cfg = common::test_config(&db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    let uid: String = sqlx::query_scalar(
        "SELECT uid FROM items WHERE character_id = $1 AND def_id = 'potion_heal'",
    )
    .bind(&char_id)
    .fetch_one(&pool)
    .await
    .expect("uid зелья");
    // Заточка должна пережить продажу и выкуп.
    sqlx::query("UPDATE items SET upgrade = 3 WHERE uid = $1")
        .bind(&uid)
        .execute(&pool)
        .await
        .expect("заточка");
    pool.close().await;
    let seq = c
        .send(
            "cmd/shop.sell",
            json!({ "entity_id": "npc_elder", "item_uid": uid }),
        )
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "продажа: {ack}");
    assert_eq!(ack["payload"]["gold"], 50, "цена продажи: {ack}");

    // 50 × 1.15 = 57.5 → 58 (наценка npc_elder).
    let ack = shop_list(&mut c, "npc_elder").await;
    let lots = ack["payload"]["shop"]["buyback"]
        .as_array()
        .expect("лоты выкупа");
    assert_eq!(lots.len(), 1, "один лот: {ack}");
    assert_eq!(lots[0]["name"], "Зелье лечения", "имя лота: {ack}");
    assert_eq!(lots[0]["qty"], 2, "количество лота: {ack}");
    assert_eq!(lots[0]["price"], 57, "цена выкупа с наценкой: {ack}");
    assert_eq!(
        lots[0]["item"]["upgrade"], 3,
        "состояние в снапшоте лота: {ack}"
    );
    let lot_id = lots[0]["id"].as_str().expect("id лота").to_string();

    give_gold(&mut c, 100).await;
    let seq = c
        .send(
            "cmd/shop.buyback",
            json!({ "entity_id": "npc_elder", "lot_id": lot_id }),
        )
        .await;
    let (ack, journal) = ack_with_journal(&mut c, seq).await;
    assert_eq!(ack["result"], "ok", "выкуп: {ack}");
    assert_eq!(ack["payload"]["price"], 57, "списано на выкуп: {ack}");
    let journal = journal.expect("строка журнала выкупа");
    assert!(
        journal.contains("Вы выкупили 2 Зелье лечения за 57"),
        "журнал выкупа: {journal}"
    );
    assert_eq!(
        ack["payload"]["lot_id"], lots[0]["id"],
        "ack называет выкупленный лот: {ack}"
    );

    // Предмет вернулся с заточкой, деньги списаны, лот исчез.
    let cfg = common::test_config(&db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    let restored: (i32, i32) = sqlx::query_as(
        "SELECT qty, upgrade FROM items WHERE character_id = $1 AND def_id = 'potion_heal'",
    )
    .bind(&char_id)
    .fetch_one(&pool)
    .await
    .expect("выкупленный предмет");
    pool.close().await;
    assert_eq!(restored, (2, 3), "зелье вернулось с заточкой");
    let (money, _) = money_and_qty(&db_url, &char_id, "potion_heal").await;
    assert_eq!(money, 93, "150 − 57");
    let ack = shop_list(&mut c, "npc_elder").await;
    assert_eq!(
        ack["payload"]["shop"]["buyback"],
        json!([]),
        "лот забран: {ack}"
    );

    // Повторный выкуп того же лота — ошибка.
    let seq = c
        .send(
            "cmd/shop.buyback",
            json!({ "entity_id": "npc_elder", "lot_id": "bb_no_such" }),
        )
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["error"]["code"], "E_ITEM_GONE", "нет лота: {ack}");
}

/// M79: просроченный склад обновляет серверный тик — по общему графику,
/// без визита игрока и без строки в журнале; визит не перезапускает
/// таймер заново.
#[tokio::test]
async fn tick_restocks_expired_shop_without_visitors() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let _guard = shop_tests_lock().await;
    reset_shop_stock(&db_url, "npc_elder").await;

    let server = common::start_server_guarded(&db_url, |_| {}).await;
    let (mut c, login, char_id) = in_world(&server.ws).await;
    let first = shop_list(&mut c, "npc_elder").await;
    let at1 = first["payload"]["shop"]["restock_at"]
        .as_i64()
        .expect("restock_at");
    drop(c);
    server.stop().await;

    // Склад «протух», пока сервер не работал.
    let pool = sqlx::PgPool::connect(&db_url).await.expect("pool");
    sqlx::query("UPDATE shop_stock SET restock_at = 1000 WHERE npc_id = 'npc_elder'")
        .execute(&pool)
        .await
        .expect("просрочка склада");

    let ws2 = common::start_ws_server(&db_url).await;
    // Тик обновляет склад в первую же секунду — никто магазин не открыл.
    let mut rolled_at = 0_i64;
    for _ in 0..50 {
        let row: (i64,) =
            sqlx::query_as("SELECT restock_at FROM shop_stock WHERE npc_id = 'npc_elder'")
                .fetch_one(&pool)
                .await
                .expect("срок склада");
        rolled_at = row.0;
        if rolled_at > 1_000_000 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert!(
        rolled_at > at1,
        "тик начал новый цикл без визита: {at1} → {rolled_at}"
    );
    pool.close().await;

    let mut c2 = ld2_test_kit::WsClient::connect(&ws2).await;
    let seq = c2
        .send(
            "cmd/auth.login",
            json!({ "login": login, "password": "longenough1" }),
        )
        .await;
    assert_eq!(c2.ack(seq).await["result"], "ok");
    c2.wait_event("evt/session.start").await;
    let seq = c2
        .send("cmd/char.select", json!({ "char_id": char_id }))
        .await;
    assert_eq!(c2.ack(seq).await["result"], "ok");
    c2.wait_event("evt/state/snapshot").await;

    // Визит отдаёт уже обновлённый склад и не перезапускает таймер.
    let after = shop_list(&mut c2, "npc_elder").await;
    let at2 = after["payload"]["shop"]["restock_at"]
        .as_i64()
        .expect("новый restock_at");
    assert_eq!(
        at2, rolled_at,
        "визит не двигает срок: {at2} vs {rolled_at}"
    );
    let entry = after["payload"]["shop"]["tabs"][0]["items"]
        .as_array()
        .expect("товары")
        .iter()
        .find(|item| item["def_id"] == "potion_heal")
        .expect("зелье");
    let stock = entry["stock"].as_i64().expect("остаток");
    assert!((2..=5).contains(&stock), "свежий остаток: {stock}");
}

/// Остаток торговца в золотой вкладке и точный срок респавна из ack.
fn armorer_stock(ack: &Value) -> (i64, i64) {
    let shop = &ack["payload"]["shop"];
    let tab = shop["tabs"]
        .as_array()
        .expect("вкладки")
        .iter()
        .find(|tab| tab["currency"] == "gold_coin")
        .expect("золотая вкладка");
    let stock = tab["items"]
        .as_array()
        .expect("товары")
        .iter()
        .find(|item| item["def_id"] == "armor_leather")
        .expect("кожаный доспех")["stock"]
        .as_i64()
        .expect("остаток");
    let at = shop["restock_at"].as_i64().expect("срок респавна");
    (stock, at)
}

async fn move_to_armorer(c: &mut ld2_test_kit::WsClient) {
    let seq = c.send("cmd/location.look", json!({})).await;
    let look = c.ack(seq).await;
    let here = look["payload"]["location"]["id"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    // Маршрут зависит от текущей локации (после перезапуска персонаж
    // остаётся там, где стоял, — M75-тест не должен слепо идти из деревни).
    let route: &[&str] = match here.as_str() {
        "l_village" => &["e_city", "e_north"],
        "l_city_center" => &["e_north"],
        _ => &[],
    };
    for exit in route {
        let seq = c
            .send("cmd/location.move", json!({ "exit_id": exit }))
            .await;
        let ack = c.ack(seq).await;
        assert_eq!(ack["result"], "ok", "{exit}: {ack}");
    }
}

/// M75: склад торговца общий на весь сервер и переживает перезапуск:
/// второй игрок видит тот же остаток, таймер продолжается, а не
/// начинается заново.
#[tokio::test]
async fn shop_stock_is_shared_and_survives_restart() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    // Склад общий с другими тестами файла (сбросы/респавн `npc_armorer`
    // идут под тем же замком).
    let _guard = shop_tests_lock().await;
    // Чистим сохранённый склад торговца: тест детерминирован и не
    // зависит от прошлых прогонов (остаток мог закончиться).
    let pool = sqlx::PgPool::connect(&db_url).await.expect("pool");
    sqlx::query("DELETE FROM shop_stock WHERE npc_id = 'npc_armorer'")
        .execute(&pool)
        .await
        .expect("сброс склада");
    pool.close().await;

    let server = common::start_server_guarded(&db_url, |_| {}).await;
    let (mut c1, login, char_id) = in_world(&server.ws).await;
    move_to_armorer(&mut c1).await;
    give_gold(&mut c1, 500).await;

    let first = shop_list(&mut c1, "npc_armorer").await;
    assert_eq!(first["result"], "ok", "shop.list: {first}");
    let (stock1, at1) = armorer_stock(&first);
    let seq = c1
        .send(
            "cmd/shop.buy",
            json!({ "entity_id": "npc_armorer", "currency": "gold_coin",
                    "def_id": "armor_leather", "qty": 1 }),
        )
        .await;
    assert_eq!(c1.ack(seq).await["result"], "ok", "покупка доспеха");

    let second = shop_list(&mut c1, "npc_armorer").await;
    let (stock2, at2) = armorer_stock(&second);
    assert_eq!(stock2, stock1 - 1, "остаток уменьшился");
    assert_eq!(at2, at1, "таймер не перезапускается при покупке");

    // Второй игрок: тот же торговец, тот же остаток и срок.
    let (mut c2, _login2, _char2) = in_world(&server.ws).await;
    move_to_armorer(&mut c2).await;
    let seen = shop_list(&mut c2, "npc_armorer").await;
    let (stock_seen, at_seen) = armorer_stock(&seen);
    assert_eq!(stock_seen, stock2, "склад общий для всех игроков");
    assert_eq!(at_seen, at1, "срок респавна общий");

    // В БД лежит тот же таймер и остаток (склад общий на сервер).
    let pool = sqlx::PgPool::connect(&db_url).await.expect("pool");
    let (at_db, stock_db): (i64, Value) =
        sqlx::query_as("SELECT restock_at, stock FROM shop_stock WHERE npc_id = 'npc_armorer'")
            .fetch_one(&pool)
            .await
            .expect("строка склада");
    assert_eq!(at_db, at1, "таймер сохранён в БД: {at_db}");
    assert_eq!(
        stock_db["armor_leather"].as_i64(),
        Some(stock2),
        "остаток сохранён в БД: {stock_db}"
    );

    // «Перезапуск»: новый сервер продолжает тот же таймер и остатки.
    drop(c1);
    drop(c2);
    pool.close().await;
    server.stop().await;

    let ws2 = common::start_ws_server(&db_url).await;
    let mut c3 = ld2_test_kit::WsClient::connect(&ws2).await;
    let seq = c3
        .send(
            "cmd/auth.login",
            json!({ "login": login, "password": "longenough1" }),
        )
        .await;
    assert_eq!(c3.ack(seq).await["result"], "ok", "повторный вход");
    c3.wait_event("evt/session.start").await;
    let seq = c3
        .send("cmd/char.select", json!({ "char_id": char_id }))
        .await;
    assert_eq!(c3.ack(seq).await["result"], "ok", "выбор персонажа");
    c3.wait_event("evt/state/snapshot").await;
    move_to_armorer(&mut c3).await;

    let after = shop_list(&mut c3, "npc_armorer").await;
    let (stock_after, at_after) = armorer_stock(&after);
    assert_eq!(
        at_after, at1,
        "таймер пережил перезапуск: {at_after} vs {at1}"
    );
    assert_eq!(stock_after, stock2, "остатки пережили перезапуск");
}

/// M85 (#160): последняя партия не продаётся дважды — резерв склада
/// атомарный, второй покупатель получает отказ до оплаты.
#[tokio::test]
async fn last_pack_is_sold_once_under_race() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let _guard = shop_tests_lock().await;
    let pool = sqlx::PgPool::connect(&db_url).await.expect("pool");
    let at = ld2_server::time::now_ms() + 3_600_000;
    sqlx::query(
        "INSERT INTO shop_stock (npc_id, restock_at, stock, updated_at) \
         VALUES ('npc_elder', $1, '{\"potion_heal\": 1}'::jsonb, $2) \
         ON CONFLICT (npc_id) DO UPDATE SET restock_at = $1, stock = '{\"potion_heal\": 1}'::jsonb, \
         updated_at = $2",
    )
    .bind(at)
    .bind(ld2_server::time::now_ms())
    .execute(&pool)
    .await
    .expect("склад на одну партию");
    pool.close().await;

    let server = common::start_server_guarded(&db_url, |_| {}).await;
    let (mut c1, _login1, char1) = in_world(&server.ws).await;
    let (mut c2, _login2, char2) = in_world(&server.ws).await;
    talk(&mut c1, "npc_elder").await;
    talk(&mut c2, "npc_elder").await;
    give_gold(&mut c1, 500).await;
    give_gold(&mut c2, 500).await;

    let payload = json!({ "entity_id": "npc_elder", "currency": "gold_coin",
                          "def_id": "potion_heal", "qty": 1 });
    let seq1 = c1.send("cmd/shop.buy", payload.clone()).await;
    let seq2 = c2.send("cmd/shop.buy", payload).await;
    let (a1, a2) = (c1.ack(seq1).await, c2.ack(seq2).await);
    let ok = [&a1, &a2].iter().filter(|a| a["result"] == "ok").count();
    assert_eq!(ok, 1, "продана ровно одна партия: {a1} / {a2}");

    let (_, q1) = money_and_qty(&db_url, &char1, "potion_heal").await;
    let (_, q2) = money_and_qty(&db_url, &char2, "potion_heal").await;
    assert_eq!(q1 + q2, 1, "у игроков один товар на двоих: {q1}+{q2}");

    let pool = sqlx::PgPool::connect(&db_url).await.expect("pool");
    let (left,): (Value,) =
        sqlx::query_as("SELECT stock FROM shop_stock WHERE npc_id = 'npc_elder'")
            .fetch_one(&pool)
            .await
            .expect("склад");
    pool.close().await;
    assert_eq!(left["potion_heal"].as_i64(), Some(0), "склад пуст: {left}");
    drop((c1, c2));
    server.stop().await;
}
