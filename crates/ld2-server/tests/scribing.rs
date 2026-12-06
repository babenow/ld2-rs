//! M89: начертание — пергамент, чернила и свитки-заклинания.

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

/// Уровень начертателя и изученный рецепт (перекрафты учатся у тренера).
async fn learn_recipe(db_url: &str, char_id: &str, recipe_id: &str) {
    let cfg = common::test_config(db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    sqlx::query(
        "UPDATE character_professions SET level = 40, rank = 2, xp = 0 \
         WHERE character_id = $1 AND profession_id = 'scribe'",
    )
    .bind(char_id)
    .execute(&pool)
    .await
    .expect("уровень начертателя");
    ld2_server::db::craft::learn_recipe(&pool, char_id, recipe_id)
        .await
        .expect("учить рецепт");
    pool.close().await;
}

async fn learn_scribe(c: &mut ld2_test_kit::WsClient) {
    give_gold(c, 1000).await;
    let seq = c
        .send("cmd/craft.learn", json!({ "profession_id": "scribe" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "learn scribe");
    c.wait_event("evt/craft/profession").await;
}

async fn craft(c: &mut ld2_test_kit::WsClient, recipe_id: &str) -> String {
    let seq = c
        .send(
            "cmd/craft.start",
            json!({ "recipe_id": recipe_id, "qty": 1 }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "старт {recipe_id}");
    let result = wait_craft(c).await;
    assert_eq!(result["payload"]["ok"], true, "{result}");
    result["payload"]["made"][0]["uid"]
        .as_str()
        .expect("uid сделанного")
        .to_string()
}

/// M89: источники начертания — пергамент из веток, чернила из травы,
/// затем свиток мороза из собственных материалов.
#[tokio::test]
async fn scribing_crafts_parchment_ink_and_scroll() {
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
    learn_scribe(&mut c).await;

    grant(&db_url, &char_id, "branches", 4).await;
    grant(&db_url, &char_id, "herb", 3).await;
    grant(&db_url, &char_id, "tool_quill", 1).await;

    let parchment_uid = craft(&mut c, "rec_scribe_parchment").await;
    let inv = inventory(&mut c).await;
    assert_eq!(
        inv.iter()
            .find(|item| item["uid"] == parchment_uid)
            .expect("пергамент в инвентаре")["def_id"],
        "parchment"
    );

    let ink_uid = craft(&mut c, "rec_scribe_ink").await;
    let inv = inventory(&mut c).await;
    assert_eq!(
        inv.iter()
            .find(|item| item["uid"] == ink_uid)
            .expect("чернила в инвентаре")["def_id"],
        "ink"
    );

    let scroll_uid = craft(&mut c, "rec_scroll_frost").await;
    let inv = inventory(&mut c).await;
    let scroll = inv
        .iter()
        .find(|item| item["uid"] == scroll_uid)
        .expect("свиток в инвентаре");
    assert_eq!(scroll["def_id"], "scroll_frost", "{scroll}");
    assert_eq!(scroll["stats"]["damage"], 9, "{scroll}");
}

/// M89: перекрафт свитка — предыдущий свиток и материалы ступени;
/// при гарантированном шансе q1 получается базовым критом рецепта.
#[tokio::test]
async fn scribing_recraft_makes_quality_scroll() {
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
    learn_scribe(&mut c).await;

    learn_recipe(&db_url, &char_id, "rec_scroll_frost_q1").await;
    grant(&db_url, &char_id, "scroll_frost", 1).await;
    grant(&db_url, &char_id, "parchment_q2", 2).await;
    grant(&db_url, &char_id, "ink_q2", 2).await;
    grant(&db_url, &char_id, "tool_quill", 1).await;

    let uid = craft(&mut c, "rec_scroll_frost_q1").await;
    let inv = inventory(&mut c).await;
    let scroll = inv
        .iter()
        .find(|item| item["uid"] == uid)
        .expect("свиток в инвентаре");
    assert_eq!(scroll["def_id"], "scroll_frost_q1", "{scroll}");
    assert_eq!(scroll["quality"], 1, "{scroll}");
}
