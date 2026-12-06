//! M88: портняжное дело — льняная роба и перекрафт качества.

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

/// Уровень портного и изученный рецепт (перекрафты учатся у тренера).
async fn learn_recipe(db_url: &str, char_id: &str, recipe_id: &str) {
    let cfg = common::test_config(db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    sqlx::query(
        "UPDATE character_professions SET level = 40, rank = 2, xp = 0 \
         WHERE character_id = $1 AND profession_id = 'tailor'",
    )
    .bind(char_id)
    .execute(&pool)
    .await
    .expect("уровень портного");
    ld2_server::db::craft::learn_recipe(&pool, char_id, recipe_id)
        .await
        .expect("учить рецепт");
    pool.close().await;
}

async fn learn_tailor(c: &mut ld2_test_kit::WsClient) {
    give_gold(c, 1000).await;
    let seq = c
        .send("cmd/craft.learn", json!({ "profession_id": "tailor" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "learn tailor");
    c.wait_event("evt/craft/profession").await;
}

/// M88: базовый рецепт — льняная роба из ткани и шерсти.
#[tokio::test]
async fn tailoring_crafts_linen_robe() {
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
    learn_tailor(&mut c).await;

    grant(&db_url, &char_id, "cloth_linen", 5).await;
    grant(&db_url, &char_id, "wool", 2).await;
    grant(&db_url, &char_id, "tool_needle", 1).await;

    let seq = c
        .send(
            "cmd/craft.start",
            json!({ "recipe_id": "rec_tailor_robe_linen", "qty": 1 }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "старт робы");
    let result = wait_craft(&mut c).await;
    assert_eq!(result["payload"]["ok"], true, "{result}");
    let made_uid = result["payload"]["made"][0]["uid"]
        .as_str()
        .expect("uid робы")
        .to_string();
    let inv = inventory(&mut c).await;
    let robe = inv
        .iter()
        .find(|item| item["uid"] == made_uid)
        .expect("роба в инвентаре");
    assert_eq!(robe["def_id"], "robe_linen", "{robe}");
    assert_eq!(robe["slot"], "body");
}

/// M88: перекрафт ступени качества — предыдущая вещь и ткань ступени;
/// при гарантированном шансе q1 получается базовым критом рецепта.
#[tokio::test]
async fn tailoring_recraft_makes_quality_robe() {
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
    learn_tailor(&mut c).await;

    learn_recipe(&db_url, &char_id, "rec_tailor_robe_linen_q1").await;
    grant(&db_url, &char_id, "robe_linen", 1).await;
    grant(&db_url, &char_id, "cloth_silk", 8).await;
    grant(&db_url, &char_id, "wool", 3).await;
    grant(&db_url, &char_id, "tool_needle", 1).await;
    let seq = c
        .send(
            "cmd/craft.start",
            json!({ "recipe_id": "rec_tailor_robe_linen_q1", "qty": 1 }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "старт перекрафта");
    let result = wait_craft(&mut c).await;
    assert_eq!(result["payload"]["ok"], true, "{result}");
    let uid = result["payload"]["made"][0]["uid"]
        .as_str()
        .expect("uid робы")
        .to_string();
    let inv = inventory(&mut c).await;
    let robe = inv
        .iter()
        .find(|item| item["uid"] == uid)
        .expect("роба в инвентаре");
    assert_eq!(robe["def_id"], "robe_linen_q1", "{robe}");
    assert_eq!(robe["quality"], 1, "{robe}");
}
