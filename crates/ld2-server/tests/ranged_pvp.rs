//! M45: магический урон посоха/жезла и стрельба по соседним локациям.
//!
//! Отдельный test-бинарь: временный контент делает деревню `pvp`
//! (и стрелок, и волк — в неохраняемых зонах), не задевая остальные
//! тесты рангового боя.

mod common;

use common::in_world_profile;
use serde_json::json;
use std::path::PathBuf;

/// Временный контент: копия каталога, где деревня помечена `pvp` —
/// так стрельба деревня→лес и побег волка в деревню разрешены
/// (M45b: из охраняемой зоны в неохраняемую стрелять нельзя).
fn temp_content() -> PathBuf {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let tmp = std::env::temp_dir().join(format!(
        "ld2-ranged-pvp-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("время")
            .as_nanos()
    ));
    std::fs::create_dir_all(&tmp).expect("temp content");
    for entry in std::fs::read_dir(&src).expect("content dir") {
        let entry = entry.expect("entry");
        std::fs::copy(entry.path(), tmp.join(entry.file_name())).expect("copy");
    }
    let path = tmp.join("locations.json");
    let mut locs: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).expect("locations.json"))
            .expect("parse locations");
    for loc in locs["locations"].as_array_mut().expect("locations") {
        if loc["id"] == "l_village" {
            loc["flags"] = json!(["pvp"]);
        }
    }
    std::fs::write(&path, serde_json::to_string_pretty(&locs).expect("json")).expect("write");
    tmp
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
    let content = temp_content();
    let server = common::start_server_guarded(&db_url, move |cfg| {
        cfg.world.content_dir = content.clone();
    })
    .await;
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

/// Моб без дальней атаки бросает свою локацию и бежит к стрелку.
#[tokio::test]
async fn melee_mob_runs_to_the_shooter() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let content = temp_content();
    let server = common::start_server_guarded(&db_url, move |cfg| {
        cfg.world.content_dir = content.clone();
    })
    .await;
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
