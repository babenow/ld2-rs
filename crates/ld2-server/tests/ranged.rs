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

/// M45b: из охраняемой зоны (без флага `pvp`) нельзя стрелять по
/// неохраняемой — деревня «safe», лес «pvp».
#[tokio::test]
async fn cannot_shoot_from_guarded_zone() {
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
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "error", "стрельба из деревни: {ack}");
    assert_eq!(ack["error"]["code"], "E_TARGET_GONE", "{ack}");
    let message = ack["error"]["message"].as_str().unwrap_or_default();
    assert!(
        message.contains("охраняемой"),
        "подсказка про охраняемую зону: {message:?}"
    );
}

/// Дальний моб (дракон) отвечает магией, не сходя с места. Юг города и
/// склад — обе локации охраняемые, стрельба между ними разрешена.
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
