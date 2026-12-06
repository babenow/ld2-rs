//! M43: серверная очередь крафта — прогресс, крит, отмена с возвратом.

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

async fn grant(db_url: &str, char_id: &str, def_id: &str, qty: i64) {
    let cfg = common::test_config(db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    ld2_server::db::items::insert_by_type(&pool, char_id, def_id, qty)
        .await
        .expect("grant")
        .unwrap_or_else(|| panic!("нет предмета {def_id}"));
    pool.close().await;
}

async fn wait_event(c: &mut ld2_test_kit::WsClient, name: &str) -> serde_json::Value {
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let v = c.recv_json().await;
            if v["type"] == name {
                return v;
            }
        }
    })
    .await
    .unwrap_or_else(|_| panic!("нет {name}"))
}

async fn move_to_forge(c: &mut ld2_test_kit::WsClient) {
    for exit in ["e_city", "e_east"] {
        let seq = c
            .send("cmd/location.move", json!({ "exit_id": exit }))
            .await;
        assert_eq!(c.ack(seq).await["result"], "ok");
    }
}

async fn learn_blacksmith(c: &mut ld2_test_kit::WsClient) {
    give_gold(c, 1000).await;
    let seq = c
        .send("cmd/craft.learn", json!({ "profession_id": "blacksmith" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok");
    c.wait_event("evt/craft/profession").await;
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

/// Два предмета подряд, без крита: started 1/2 → result → started 2/2 → result.
#[tokio::test]
async fn craft_queue_runs_two_items() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let server = common::start_server_guarded(&db_url, |cfg| {
        cfg.gameplay.crafting.quality_chances = vec![0.0, 0.0, 0.0, 0.0];
        cfg.gameplay.crafting.quality_chance_min = 0.0;
        cfg.gameplay.crafting.quality_chance_max = 1.0;
        cfg.gameplay.crafting.time_scale = 0.01;
    })
    .await;
    let (mut c, _login, char_id) = in_world(&server.ws).await;
    common::learn_all_recipes(&db_url, &char_id).await;
    learn_blacksmith(&mut c).await;
    move_to_forge(&mut c).await;
    grant(&db_url, &char_id, "ingot_copper", 200).await;
    grant(&db_url, &char_id, "wood_oak", 10).await;
    grant(&db_url, &char_id, "leather_pad", 10).await;
    grant(&db_url, &char_id, "hammer", 1).await;

    let seq = c
        .send(
            "cmd/craft.queue",
            json!({ "recipe_id": "rec_forge_sword_copper", "qty": 2 }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "старт очереди");
    let started = wait_event(&mut c, "evt/craft/started").await;
    assert_eq!(started["payload"]["index"], 1);
    assert_eq!(started["payload"]["total"], 2);
    let result = wait_event(&mut c, "evt/craft/result").await;
    assert_eq!(result["payload"]["ok"], true, "{result}");
    let started2 = wait_event(&mut c, "evt/craft/started").await;
    assert_eq!(started2["payload"]["index"], 2);
    let result2 = wait_event(&mut c, "evt/craft/result").await;
    assert_eq!(result2["payload"]["ok"], true, "{result2}");

    let inv = inventory(&mut c).await;
    let swords: i64 = inv
        .iter()
        .filter(|item| item["def_id"] == "sword_copper")
        .filter_map(|item| item["qty"].as_i64())
        .sum();
    assert_eq!(swords, 2, "два меча: {inv:?}");
}

/// Крит в процессе: сначала started, затем crit (q1), затем result q1.
#[tokio::test]
async fn craft_queue_crits_to_q1() {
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
    common::learn_all_recipes(&db_url, &char_id).await;
    learn_blacksmith(&mut c).await;
    move_to_forge(&mut c).await;
    grant(&db_url, &char_id, "ingot_copper", 45).await;
    grant(&db_url, &char_id, "wood_oak", 1).await;
    grant(&db_url, &char_id, "leather_pad", 1).await;
    grant(&db_url, &char_id, "hammer", 1).await;

    let seq = c
        .send(
            "cmd/craft.queue",
            json!({ "recipe_id": "rec_forge_sword_copper", "qty": 1 }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok");
    wait_event(&mut c, "evt/craft/started").await;
    let crit = wait_event(&mut c, "evt/craft/crit").await;
    assert_eq!(crit["payload"]["quality"], 1, "{crit}");
    let result = wait_event(&mut c, "evt/craft/result").await;
    assert_eq!(result["payload"]["ok"], true);
    let uid = result["payload"]["made"][0]["uid"]
        .as_str()
        .expect("uid")
        .to_string();
    let inv = inventory(&mut c).await;
    let sword = inv.iter().find(|item| item["uid"] == uid).expect("меч");
    assert_eq!(sword["def_id"], "sword_copper_q1", "{sword}");
}

/// Отмена очереди возвращает материалы и чистит прогресс.
#[tokio::test]
async fn craft_cancel_refunds_inputs() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let server = common::start_server_guarded(&db_url, |cfg| {
        cfg.gameplay.crafting.quality_chances = vec![0.0, 0.0, 0.0, 0.0];
        cfg.gameplay.crafting.quality_chance_min = 0.0;
        cfg.gameplay.crafting.time_scale = 1.0;
    })
    .await;
    let (mut c, _login, char_id) = in_world(&server.ws).await;
    common::learn_all_recipes(&db_url, &char_id).await;
    learn_blacksmith(&mut c).await;
    move_to_forge(&mut c).await;
    grant(&db_url, &char_id, "ingot_copper", 45).await;
    grant(&db_url, &char_id, "wood_oak", 1).await;
    grant(&db_url, &char_id, "leather_pad", 1).await;
    grant(&db_url, &char_id, "hammer", 1).await;

    let seq = c
        .send(
            "cmd/craft.queue",
            json!({ "recipe_id": "rec_forge_sword_copper", "qty": 1 }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok");
    wait_event(&mut c, "evt/craft/started").await;
    let seq = c.send("cmd/craft.cancel", json!({})).await;
    assert_eq!(c.ack(seq).await["result"], "ok");
    let cleared = wait_event(&mut c, "evt/craft/queue_cleared").await;
    assert_eq!(cleared["payload"]["reason"], "cancelled");
    // M60 (заказчик): имя изделия для строки «Изготовление … прервано».
    assert_eq!(cleared["payload"]["item_name"], "Медный меч");

    let inv = inventory(&mut c).await;
    let ingots: i64 = inv
        .iter()
        .filter(|item| item["def_id"] == "ingot_copper")
        .filter_map(|item| item["qty"].as_i64())
        .sum();
    assert_eq!(ingots, 45, "слитки возвращены: {inv:?}");
}

/// M43e: любой крафт может провалиться — как добыча руды; материалы
/// списаны, предмета нет, опыт частичный.
#[tokio::test]
async fn craft_queue_can_fail_without_item() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let server = common::start_server_guarded(&db_url, |cfg| {
        cfg.gameplay.crafting.success_chance_base = 0.0;
        cfg.gameplay.crafting.success_chance_min = 0.0;
        cfg.gameplay.crafting.quality_chances = vec![0.0, 0.0, 0.0, 0.0];
        cfg.gameplay.crafting.quality_chance_min = 0.0;
        cfg.gameplay.crafting.time_scale = 0.01;
    })
    .await;
    let (mut c, _login, char_id) = in_world(&server.ws).await;
    common::learn_all_recipes(&db_url, &char_id).await;
    learn_blacksmith(&mut c).await;
    move_to_forge(&mut c).await;
    grant(&db_url, &char_id, "ingot_copper", 45).await;
    grant(&db_url, &char_id, "wood_oak", 1).await;
    grant(&db_url, &char_id, "leather_pad", 1).await;
    grant(&db_url, &char_id, "hammer", 1).await;

    let seq = c
        .send(
            "cmd/craft.queue",
            json!({ "recipe_id": "rec_forge_sword_copper", "qty": 1 }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "старт очереди");
    wait_event(&mut c, "evt/craft/started").await;
    let result = wait_event(&mut c, "evt/craft/result").await;
    assert_eq!(result["payload"]["ok"], false, "провал: {result}");
    assert!(
        result["payload"]["made"]
            .as_array()
            .is_some_and(Vec::is_empty),
        "предмета нет: {result}"
    );

    let journal = wait_event(&mut c, "evt/journal/message").await;
    let text = journal["payload"]["text"].as_str().unwrap_or_default();
    assert!(
        text.contains("Вам не удалось выковать") && text.contains("медный меч"),
        "личная строка провала: {journal}"
    );

    let prof = wait_event(&mut c, "evt/craft/profession").await;
    let gain = prof["payload"]["gain"].as_i64().unwrap_or(0);
    assert!(gain > 0, "частичный опыт за провал: {prof}");

    let inv = inventory(&mut c).await;
    let ingots: i64 = inv
        .iter()
        .filter(|item| item["def_id"] == "ingot_copper")
        .filter_map(|item| item["qty"].as_i64())
        .sum();
    assert_eq!(ingots, 0, "материалы списаны: {inv:?}");
    assert!(
        !inv.iter().any(|item| item["def_id"] == "sword_copper"),
        "меча нет: {inv:?}"
    );
}

/// M43e: материалы списываются с событиями рюкзака (реальное время),
/// а успешный крафт даёт громкую строку журнала с названием предмета.
#[tokio::test]
async fn craft_reports_materials_and_broadcasts_item() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let server = common::start_server_guarded(&db_url, |cfg| {
        cfg.gameplay.crafting.quality_chances = vec![0.0, 0.0, 0.0, 0.0];
        cfg.gameplay.crafting.quality_chance_min = 0.0;
        cfg.gameplay.crafting.time_scale = 0.01;
    })
    .await;
    let (mut c, _login, char_id) = in_world(&server.ws).await;
    common::learn_all_recipes(&db_url, &char_id).await;
    learn_blacksmith(&mut c).await;
    move_to_forge(&mut c).await;
    grant(&db_url, &char_id, "ingot_copper", 45).await;
    grant(&db_url, &char_id, "wood_oak", 1).await;
    grant(&db_url, &char_id, "leather_pad", 1).await;
    grant(&db_url, &char_id, "hammer", 1).await;

    let seq = c
        .send(
            "cmd/craft.queue",
            json!({ "recipe_id": "rec_forge_sword_copper", "qty": 1 }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok");
    let mut saw_removed = false;
    tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let v = c.recv_json().await;
            if v["type"] == "evt/item/state" || v["type"] == "evt/item/removed" {
                saw_removed = true;
            }
            if v["type"] == "evt/craft/started" {
                break;
            }
        }
    })
    .await
    .expect("старт очереди");
    assert!(saw_removed, "списание материалов видно в рюкзаке");

    let result = wait_event(&mut c, "evt/craft/result").await;
    assert_eq!(result["payload"]["ok"], true, "{result}");
    let journal = wait_event(&mut c, "evt/journal/message").await;
    let text = journal["payload"]["text"].as_str().unwrap_or_default();
    assert!(
        text.contains("Вы выковали") && text.contains("медный меч"),
        "личная строка: {journal}"
    );
}

/// M68: старт второго сервера на общей БД не возвращает материалы
/// активного крафта первого экземпляра — иначе параллельные тесты
/// «возвращали» чужие слитки (флейк CI `craft_queue_can_fail_without_item`).
/// Возврат теперь делается при входе персонажа (см. соседний тест).
#[tokio::test]
async fn second_server_start_keeps_foreign_active_craft() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let server = common::start_server_guarded(&db_url, |cfg| {
        cfg.gameplay.crafting.success_chance_base = 0.0;
        cfg.gameplay.crafting.success_chance_min = 0.0;
        // 30 с × 0.5 — крафт гарантированно «в полёте», пока стартует второй.
        cfg.gameplay.crafting.time_scale = 0.5;
    })
    .await;
    let (mut c, _login, char_id) = in_world(&server.ws).await;
    common::learn_all_recipes(&db_url, &char_id).await;
    learn_blacksmith(&mut c).await;
    move_to_forge(&mut c).await;
    grant(&db_url, &char_id, "ingot_copper", 45).await;
    grant(&db_url, &char_id, "wood_oak", 1).await;
    grant(&db_url, &char_id, "leather_pad", 1).await;
    grant(&db_url, &char_id, "hammer", 1).await;

    let seq = c
        .send(
            "cmd/craft.queue",
            json!({ "recipe_id": "rec_forge_sword_copper", "qty": 1 }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "старт очереди");
    wait_event(&mut c, "evt/craft/started").await;

    // Второй сервер: его `refund_on_start` не должен трогать чужой крафт.
    let second = common::start_server_guarded(&db_url, |_| {}).await;
    let inv = inventory(&mut c).await;
    let ingots: i64 = inv
        .iter()
        .filter(|item| item["def_id"] == "ingot_copper")
        .filter_map(|item| item["qty"].as_i64())
        .sum();
    assert_eq!(ingots, 0, "материалы чужого крафта не возвращены: {inv:?}");
    drop(second);

    let seq = c.send("cmd/craft.cancel", json!({})).await;
    assert_eq!(c.ack(seq).await["result"], "ok");
    wait_event(&mut c, "evt/craft/queue_cleared").await;
}

/// M68: материалы крафта, прерванного падением сервера, возвращаются при
/// следующем входе в мир (раньше это делал старт сервера — и трогал чужие).
#[tokio::test]
async fn crash_leftover_inputs_refund_on_login() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let server = common::start_server_guarded(&db_url, |cfg| {
        cfg.gameplay.crafting.success_chance_base = 0.0;
        cfg.gameplay.crafting.success_chance_min = 0.0;
        cfg.gameplay.crafting.time_scale = 0.5;
    })
    .await;
    let (mut c, login, char_id) = in_world(&server.ws).await;
    common::learn_all_recipes(&db_url, &char_id).await;
    learn_blacksmith(&mut c).await;
    move_to_forge(&mut c).await;
    grant(&db_url, &char_id, "ingot_copper", 45).await;
    grant(&db_url, &char_id, "wood_oak", 1).await;
    grant(&db_url, &char_id, "leather_pad", 1).await;
    grant(&db_url, &char_id, "hammer", 1).await;

    let seq = c
        .send(
            "cmd/craft.queue",
            json!({ "recipe_id": "rec_forge_sword_copper", "qty": 1 }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "старт очереди");
    wait_event(&mut c, "evt/craft/started").await;

    // «Падение»: сервер гаснет вместе с очередью, входы остались в БД.
    drop(c);
    server.stop().await;
    let ws2 = common::start_ws_server(&db_url).await;
    let mut c2 = ld2_test_kit::WsClient::connect(&ws2).await;
    let seq = c2
        .send(
            "cmd/auth.login",
            json!({ "login": login, "password": "longenough1" }),
        )
        .await;
    assert_eq!(c2.ack(seq).await["result"], "ok");
    c2.wait_event("evt/session.start").await;

    let inv = inventory(&mut c2).await;
    let ingots: i64 = inv
        .iter()
        .filter(|item| item["def_id"] == "ingot_copper")
        .filter_map(|item| item["qty"].as_i64())
        .sum();
    assert_eq!(ingots, 45, "материалы возвращены при входе: {inv:?}");

    let cfg = common::test_config(&db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    let active = ld2_server::db::craft::active_inputs(&pool, &char_id)
        .await
        .expect("активный крафт");
    pool.close().await;
    assert!(active.is_none(), "запись активного крафта очищена");
}

/// M69: у выкованной вещи — история мастера и дата; при первом
/// надевании предмет становится персональным с ником владельца.
#[tokio::test]
async fn crafted_item_has_history_and_binds_on_equip() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let server = common::start_server_guarded(&db_url, |cfg| {
        cfg.gameplay.crafting.quality_chances = vec![0.0, 0.0, 0.0, 0.0];
        cfg.gameplay.crafting.quality_chance_min = 0.0;
        cfg.gameplay.crafting.quality_chance_max = 1.0;
        cfg.gameplay.crafting.time_scale = 0.01;
    })
    .await;
    let (mut c, _login, char_id) = in_world(&server.ws).await;
    common::learn_all_recipes(&db_url, &char_id).await;
    learn_blacksmith(&mut c).await;
    move_to_forge(&mut c).await;
    grant(&db_url, &char_id, "ingot_copper", 45).await;
    grant(&db_url, &char_id, "wood_oak", 1).await;
    grant(&db_url, &char_id, "leather_pad", 1).await;
    grant(&db_url, &char_id, "hammer", 1).await;

    let seq = c
        .send(
            "cmd/craft.queue",
            json!({ "recipe_id": "rec_forge_sword_copper", "qty": 1 }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok");
    wait_event(&mut c, "evt/craft/started").await;
    let result = wait_event(&mut c, "evt/craft/result").await;
    assert_eq!(result["payload"]["ok"], true, "{result}");
    let uid = result["payload"]["made"][0]["uid"]
        .as_str()
        .expect("uid")
        .to_string();

    let inv = inventory(&mut c).await;
    let sword = inv
        .iter()
        .find(|item| item["uid"] == uid)
        .expect("выкованный меч");
    let history = sword["history"].as_array().expect("история");
    assert_eq!(history.len(), 1, "один шаг: {sword}");
    assert_eq!(history[0]["kind"], "anvil", "станок наковальня");
    let actor = history[0]["actor"].as_str().unwrap_or_default().to_string();
    assert!(!actor.is_empty(), "ник мастера: {sword}");
    assert!(
        history[0]["at"].as_i64().unwrap_or(0) > 0,
        "дата шага: {sword}"
    );
    assert!(
        !sword["personal"].as_bool().unwrap_or(false),
        "до надевания не персональный: {sword}"
    );

    // Надеваем — bind on equip + владелец.
    let seq = c
        .send(
            "cmd/item.equip",
            json!({ "item_uid": uid, "slot": "main_hand" }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "надевание");
    let inv = inventory(&mut c).await;
    let sword = inv
        .iter()
        .find(|item| item["uid"] == uid)
        .expect("меч после надевания");
    assert_eq!(sword["personal"], true, "печать при надевании: {sword}");
    assert_eq!(sword["owner"], actor, "владелец — мастер: {sword}");
}
