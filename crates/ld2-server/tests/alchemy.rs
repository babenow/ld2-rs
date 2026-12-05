//! M87: алхимия — зелья лечения и маны, комбинированный эликсир.

mod common;

use common::in_world;
use serde_json::json;

async fn give_gold(c: &mut ld2_test_kit::WsClient, amount: i64) {
    let seq = c
        .send(
            "cmd/chat.send",
            json!({ "channel": "system", "text": format!("/scenario gold {amount}") }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok");
}

/// Выдать предмет напрямую в БД (обходим `/scenario give`).
async fn grant(db_url: &str, char_id: &str, def_id: &str, qty: i64) {
    let cfg = common::test_config(db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    ld2_server::db::items::insert_by_type(&pool, char_id, def_id, qty)
        .await
        .expect("grant")
        .unwrap_or_else(|| panic!("нет предмета {def_id}"));
    pool.close().await;
}

/// M90: алхимический стол — в лаборатории за академией магии.
async fn move_route(c: &mut ld2_test_kit::WsClient, route: &[&str]) {
    for exit in route {
        let seq = c
            .send("cmd/location.move", json!({ "exit_id": exit }))
            .await;
        let ack = c.ack(seq).await;
        assert_eq!(ack["result"], "ok", "{exit}: {ack}");
    }
}

/// Текущие hp/mp персонажа напрямую (зелье проверяем от низкого старта).
async fn set_resources(db_url: &str, char_id: &str, hp: i32, mp: i32) {
    let cfg = common::test_config(db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    sqlx::query("UPDATE characters SET hp_cur = $1, mp_cur = $2 WHERE id = $3")
        .bind(hp)
        .bind(mp)
        .bind(char_id)
        .execute(&pool)
        .await
        .expect("hp/mp");
    pool.close().await;
}

async fn wait_craft(c: &mut ld2_test_kit::WsClient) -> serde_json::Value {
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let v = c.recv_json().await;
            if v["type"] == "evt/craft/result" {
                return v;
            }
        }
    })
    .await
    .expect("evt/craft/result")
}

async fn inventory(c: &mut ld2_test_kit::WsClient) -> Vec<serde_json::Value> {
    let seq = c
        .send("cmd/state.resync", json!({ "last_state_version": 1 }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok");
    let snap = c.wait_event("evt/state/snapshot").await;
    snap["payload"]["char"]["inventory"]
        .as_array()
        .cloned()
        .expect("inventory")
}

async fn learn_alchemist(c: &mut ld2_test_kit::WsClient) {
    give_gold(c, 1000).await;
    let seq = c
        .send("cmd/craft.learn", json!({ "profession_id": "alchemist" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "learn alchemist");
    c.wait_event("evt/craft/profession").await;
}

/// Ждём патч ресурсов от `item.use` (hp/mp).
async fn wait_stats(c: &mut ld2_test_kit::WsClient) -> serde_json::Value {
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let v = c.recv_json().await;
            if v["type"] == "evt/char/stats" {
                return v;
            }
        }
    })
    .await
    .expect("evt/char/stats")
}

async fn use_item(c: &mut ld2_test_kit::WsClient, uid: &str) {
    let seq = c.send("cmd/item.use", json!({ "item_uid": uid })).await;
    assert_eq!(c.ack(seq).await["result"], "ok", "item.use {uid}");
}

/// Уровень алхимика и изученный рецепт (перекрафты учатся у тренера).
async fn learn_recipe(db_url: &str, char_id: &str, recipe_id: &str) {
    let cfg = common::test_config(db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    sqlx::query(
        "UPDATE character_professions SET level = 40, rank = 1, xp = 0 \
         WHERE character_id = $1 AND profession_id = 'alchemist'",
    )
    .bind(char_id)
    .execute(&pool)
    .await
    .expect("уровень алхимика");
    assert!(
        ld2_server::db::craft::learn_recipe(&pool, char_id, recipe_id)
            .await
            .expect("учить рецепт"),
        "рецепт {recipe_id} уже был изучен"
    );
    pool.close().await;
}

/// M87: зелье лечения возвращает HP, зелье маны — MP, эликсир — оба.
#[tokio::test]
async fn alchemy_crafts_heal_and_mana_potions() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let server = common::start_server_guarded(&db_url, |cfg| {
        cfg.gameplay.crafting.quality_chances = vec![0.0, 0.0, 0.0, 0.0];
        cfg.gameplay.crafting.time_scale = 0.01;
    })
    .await;
    let (mut c, _login, char_id) = in_world(&server.ws).await;
    learn_alchemist(&mut c).await;
    move_route(&mut c, &["e_city", "e_north", "e_west", "e_west"]).await;

    // Лечение: трава + колба-расходник, крафт базового зелья.
    grant(&db_url, &char_id, "herb", 4).await;
    grant(&db_url, &char_id, "flask_q1", 2).await;
    let seq = c
        .send(
            "cmd/craft.start",
            json!({ "recipe_id": "rec_potion_heal", "qty": 1 }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "старт лечения");
    let result = wait_craft(&mut c).await;
    assert_eq!(result["payload"]["ok"], true, "{result}");
    let heal_uid = result["payload"]["made"][0]["uid"]
        .as_str()
        .expect("uid лечения")
        .to_string();

    set_resources(&db_url, &char_id, 10, 0).await;
    use_item(&mut c, &heal_uid).await;
    let stats = wait_stats(&mut c).await;
    let hp = &stats["payload"]["patch"]["hp"];
    assert_eq!(hp["cur"], 40, "10 + 30 лечения: {stats}");
    assert!(stats["payload"]["patch"]["mp"].is_null(), "{stats}");

    // Мана: трава + эссенция.
    grant(&db_url, &char_id, "herb", 2).await;
    grant(&db_url, &char_id, "essence_q1", 1).await;
    let seq = c
        .send(
            "cmd/craft.start",
            json!({ "recipe_id": "rec_potion_mana", "qty": 1 }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "старт маны");
    let result = wait_craft(&mut c).await;
    assert_eq!(result["payload"]["ok"], true, "{result}");
    let mana_uid = result["payload"]["made"][0]["uid"]
        .as_str()
        .expect("uid маны")
        .to_string();

    set_resources(&db_url, &char_id, 40, 5).await;
    use_item(&mut c, &mana_uid).await;
    let stats = wait_stats(&mut c).await;
    let mp = &stats["payload"]["patch"]["mp"];
    assert_eq!(mp["cur"], 30, "5 + 25 маны: {stats}");
    assert!(stats["payload"]["patch"]["hp"].is_null(), "{stats}");

    // Эликсир: оба ресурса в одном патче.
    grant(&db_url, &char_id, "potion_elixir", 1).await;
    let inv = inventory(&mut c).await;
    let elixir_uid = inv
        .iter()
        .find(|item| item["def_id"] == "potion_elixir")
        .and_then(|item| item["uid"].as_str())
        .expect("эликсир в инвентаре")
        .to_string();
    set_resources(&db_url, &char_id, 10, 10).await;
    use_item(&mut c, &elixir_uid).await;
    let stats = wait_stats(&mut c).await;
    assert_eq!(stats["payload"]["patch"]["hp"]["cur"], 30, "{stats}");
    assert_eq!(stats["payload"]["patch"]["mp"]["cur"], 30, "{stats}");
}

/// M87: перекрафт ступени качества — предыдущее зелье + эссенция; при
/// гарантированном шансе ступень q1 получается базовым критом рецепта
/// (quality_chances[0] = 1.0).
#[tokio::test]
async fn alchemy_merges_three_potions_into_quality_one() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let server = common::start_server_guarded(&db_url, |cfg| {
        cfg.gameplay.crafting.quality_chances = vec![1.0, 1.0, 1.0, 1.0];
        cfg.gameplay.crafting.quality_chance_max = 1.0;
        cfg.gameplay.crafting.time_scale = 0.01;
    })
    .await;
    let (mut c, _login, char_id) = in_world(&server.ws).await;
    learn_alchemist(&mut c).await;
    move_route(&mut c, &["e_city", "e_north", "e_west", "e_west"]).await;

    learn_recipe(&db_url, &char_id, "rec_potion_heal_q1").await;
    grant(&db_url, &char_id, "potion_heal", 3).await;
    grant(&db_url, &char_id, "essence_q2", 2).await;
    grant(&db_url, &char_id, "flask_q2", 1).await;
    let seq = c
        .send(
            "cmd/craft.start",
            json!({ "recipe_id": "rec_potion_heal_q1", "qty": 1 }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "старт улучшения");
    let result = wait_craft(&mut c).await;
    assert_eq!(result["payload"]["ok"], true, "{result}");
    let uid = result["payload"]["made"][0]["uid"]
        .as_str()
        .expect("uid зелья")
        .to_string();
    let inv = inventory(&mut c).await;
    let potion = inv
        .iter()
        .find(|item| item["uid"] == uid)
        .expect("зелье в инвентаре");
    assert_eq!(potion["def_id"], "potion_heal_q1", "{potion}");
    assert_eq!(potion["quality"], 1, "{potion}");
}
