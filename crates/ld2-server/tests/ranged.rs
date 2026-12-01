//! M45: магический урон посоха/жезла, дистанционное оружие и стрельба
//! по соседним локациям (лук/посох/жезл), ответка мобов.

mod common;

use common::in_world_profile;
use serde_json::json;

async fn grant(db_url: &str, char_id: &str, def_id: &str, qty: i64) {
    let cfg = common::test_config(db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    ld2_server::db::items::insert_by_type(&pool, char_id, def_id, qty)
        .await
        .expect("grant")
        .unwrap_or_else(|| panic!("нет предмета {def_id}"));
    pool.close().await;
}

async fn snapshot(c: &mut ld2_test_kit::WsClient) -> serde_json::Value {
    let seq = c
        .send("cmd/state.resync", json!({ "last_state_version": 1 }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "resync");
    c.wait_event("evt/state/snapshot").await
}

async fn equip(c: &mut ld2_test_kit::WsClient, def_id: &str) {
    let snap = snapshot(c).await;
    let uid = snap["payload"]["char"]["inventory"]
        .as_array()
        .and_then(|items| items.iter().find(|i| i["def_id"] == def_id))
        .and_then(|item| item["uid"].as_str())
        .unwrap_or_else(|| panic!("нет предмета {def_id} в инвентаре"))
        .to_string();
    let seq = c
        .send(
            "cmd/item.equip",
            json!({ "item_uid": uid, "slot": "main_hand" }),
        )
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "надеть {def_id}: {ack}");
}

/// Маг с посохом бьёт волка из соседнего леса магией: событие
/// `evt/combat/hit` с kind=magic и уроном, цель видна в снапшоте
/// с пометкой локации.
#[tokio::test]
async fn staff_strikes_mob_in_adjacent_location_with_magic() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let server = common::start_server_guarded(&db_url, |_| {}).await;
    let (mut c, _login, char_id) = in_world_profile(&server.ws, "mage").await;
    grant(&db_url, &char_id, "staff_copper", 1).await;
    equip(&mut c, "staff_copper").await;

    // Волк из леса виден «рядом» и помечен локацией.
    let snap = snapshot(&mut c).await;
    let entities = snap["payload"]["location"]["entities"]
        .as_array()
        .expect("entities");
    let wolf = entities
        .iter()
        .find(|e| e["id"] == "m_3")
        .expect("волк из соседнего леса");
    assert_eq!(wolf["nearby"], true, "{wolf}");
    assert_eq!(wolf["location"], "l_forest", "{wolf}");
    assert_eq!(wolf["location_name"], "Черный лес", "{wolf}");

    let seq = c
        .send("cmd/combat.attack", json!({ "target_id": "m_3" }))
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "стрельба по соседней локации: {ack}");

    let hit = c.wait_event("evt/combat/hit").await;
    assert_eq!(hit["payload"]["kind"], "magic", "магический удар: {hit}");
    assert!(
        hit["payload"]["amount"].as_i64().unwrap_or(0) > 0,
        "урон положителен: {hit}"
    );
    let text = hit["payload"]["text"].as_str().unwrap_or_default();
    assert!(text.contains("магией"), "строка удара: {text:?}");
}

/// Ближним оружием по соседней локации не достать.
#[tokio::test]
async fn melee_weapon_cannot_reach_adjacent_location() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let server = common::start_server_guarded(&db_url, |_| {}).await;
    let (mut c, _login, char_id) = in_world_profile(&server.ws, "warrior").await;
    grant(&db_url, &char_id, "sword_copper", 1).await;
    equip(&mut c, "sword_copper").await;

    let seq = c
        .send("cmd/combat.attack", json!({ "target_id": "m_3" }))
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "error", "мечом по лесу: {ack}");
    assert_eq!(ack["error"]["code"], "E_TARGET_GONE", "{ack}");
    let message = ack["error"]["message"].as_str().unwrap_or_default();
    assert!(
        message.contains("другой локации"),
        "подсказка про дистанцию: {message:?}"
    );
}

/// Моб без дальней атаки бросает свою локацию и бежит к стрелку.
#[tokio::test]
async fn melee_mob_runs_to_the_shooter() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let server = common::start_server_guarded(&db_url, |_| {}).await;
    let (mut c, _login, char_id) = in_world_profile(&server.ws, "mage").await;
    grant(&db_url, &char_id, "staff_copper", 1).await;
    equip(&mut c, "staff_copper").await;

    let seq = c
        .send("cmd/combat.attack", json!({ "target_id": "m_3" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "атака волка");

    // Волк прибегает: spawn с текстом «… прибегает к вам» в деревне.
    let spawn = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let evt = c.recv_json().await;
            if evt["type"] == "evt/entity/spawn"
                && evt["payload"]["entity"]["id"] == "m_3"
                && evt["payload"]["location_id"] == "l_village"
            {
                return evt;
            }
        }
    })
    .await
    .expect("волк прибежал");
    let text = spawn["payload"]["text"].as_str().unwrap_or_default();
    assert!(text.contains("прибегает"), "строка прихода: {text:?}");

    // Теперь волк — в локации стрелка, уже без пометки «рядом».
    let snap = snapshot(&mut c).await;
    assert_eq!(snap["payload"]["location"]["id"], "l_village");
    let entities = snap["payload"]["location"]["entities"]
        .as_array()
        .expect("entities");
    let wolf = entities
        .iter()
        .find(|e| e["id"] == "m_3")
        .expect("волк в деревне");
    assert!(
        wolf.get("nearby").is_none(),
        "моб своей локации без пометки: {wolf}"
    );
}

/// Дальний моб (дракон) отвечает магией, не сходя с места.
#[tokio::test]
async fn ranged_mob_answers_without_leaving() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let server = common::start_server_guarded(&db_url, |_| {}).await;
    let (mut c, _login, char_id) = in_world_profile(&server.ws, "mage").await;
    grant(&db_url, &char_id, "staff_copper", 1).await;
    equip(&mut c, "staff_copper").await;

    // Деревня → центр города → юг города (склад по соседству).
    for exit in ["e_city", "e_south"] {
        let seq = c
            .send("cmd/location.move", json!({ "exit_id": exit }))
            .await;
        assert_eq!(c.ack(seq).await["result"], "ok", "переход {exit}");
        c.wait_event("evt/location/changed").await;
    }
    let snap = snapshot(&mut c).await;
    assert_eq!(snap["payload"]["location"]["id"], "l_city_south");

    let seq = c
        .send("cmd/combat.attack", json!({ "target_id": "m_dragon" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "стрельба по дракону");

    // Ответка дракона — магический удар по стрелку в его локации.
    let hit = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let evt = c.recv_json().await;
            if evt["type"] == "evt/combat/hit" && evt["payload"]["source"] == "m_dragon" {
                return evt;
            }
        }
    })
    .await
    .expect("дракон ответил");
    assert_eq!(hit["payload"]["kind"], "magic", "ответка магией: {hit}");
    // Стрелок остался на юге города — дракон не прибежал.
    let snap = snapshot(&mut c).await;
    assert_eq!(snap["payload"]["location"]["id"], "l_city_south");
}
