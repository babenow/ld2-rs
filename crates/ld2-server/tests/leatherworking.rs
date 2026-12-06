//! M86: кожевенное дело — выделка кожи и кожаный жилет.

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

/// Выдать предмет напрямую в БД (обходим 45+ команд `/scenario give`).
async fn grant(db_url: &str, char_id: &str, def_id: &str, qty: i64) {
    let cfg = common::test_config(db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    ld2_server::db::items::insert_by_type(&pool, char_id, def_id, qty)
        .await
        .expect("grant")
        .unwrap_or_else(|| panic!("нет предмета {def_id}"));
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

async fn set_progress(db_url: &str, char_id: &str, level: i32, rank: i32) {
    let cfg = common::test_config(db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    sqlx::query(
        "UPDATE character_professions SET level = $1, rank = $2, xp = 0 \
         WHERE character_id = $3 AND profession_id = 'leatherworking'",
    )
    .bind(level)
    .bind(rank)
    .bind(char_id)
    .execute(&pool)
    .await
    .expect("уровень кожевника");
    pool.close().await;
}

async fn learn_leatherworking(c: &mut ld2_test_kit::WsClient) {
    give_gold(c, 1000).await;
    let seq = c
        .send(
            "cmd/craft.learn",
            json!({ "profession_id": "leatherworking" }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "learn leatherworking");
    c.wait_event("evt/craft/profession").await;
}

/// M86: ранг 1 — жилет из кожи, ранг 2 — выделка хорошей кожи.
#[tokio::test]
async fn leatherworking_crafts_vest_and_tans_hide() {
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
    common::learn_all_recipes(&db_url, &char_id).await;
    learn_leatherworking(&mut c).await;

    grant(&db_url, &char_id, "leather", 8).await;
    grant(&db_url, &char_id, "hide_scraps", 2).await;
    grant(&db_url, &char_id, "skinning_knife", 1).await;

    let seq = c
        .send(
            "cmd/craft.start",
            json!({ "recipe_id": "rec_lw_leather_vest", "qty": 1 }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "старт жилета");
    let result = wait_craft(&mut c).await;
    assert_eq!(result["payload"]["ok"], true, "{result}");
    let made_uid = result["payload"]["made"][0]["uid"]
        .as_str()
        .expect("uid жилета")
        .to_string();
    let inv = inventory(&mut c).await;
    let vest = inv
        .iter()
        .find(|item| item["uid"] == made_uid)
        .expect("жилет в инвентаре");
    assert_eq!(vest["def_id"], "armor_leather_vest", "{vest}");
    assert_eq!(vest["slot"], "body");

    // Ранг 2: хорошая кожа из шкур ранга 2.
    set_progress(&db_url, &char_id, 50, 2).await;
    grant(&db_url, &char_id, "hide_q2", 3).await;
    let seq = c
        .send(
            "cmd/craft.start",
            json!({ "recipe_id": "rec_lw_tan_2", "qty": 1 }),
        )
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "старт выделки: {ack}");
    let result = wait_craft(&mut c).await;
    assert_eq!(result["payload"]["ok"], true, "выделка: {result}");
    let made_uid = result["payload"]["made"][0]["uid"]
        .as_str()
        .expect("uid кожи")
        .to_string();
    let inv = inventory(&mut c).await;
    let leather = inv
        .iter()
        .find(|item| item["uid"] == made_uid)
        .expect("кожа в инвентаре");
    assert_eq!(leather["def_id"], "leather_q2", "{leather}");
}
