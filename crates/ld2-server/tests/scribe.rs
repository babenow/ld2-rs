//! M104: начертатель — руны, великие руны, рунные слова и разбор.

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

async fn grant(db_url: &str, char_id: &str, def_id: &str, qty: i64) -> String {
    let cfg = common::test_config(db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    let row = ld2_server::db::items::insert_by_type(&pool, char_id, def_id, qty)
        .await
        .expect("grant")
        .unwrap_or_else(|| panic!("нет предмета {def_id}"));
    pool.close().await;
    row.uid
}

async fn set_rank(db_url: &str, char_id: &str, rank: i32) {
    let cfg = common::test_config(db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    sqlx::query(
        "UPDATE character_professions SET rank = $1, level = 250, xp = 0 \
         WHERE character_id = $2 AND profession_id = 'scribe'",
    )
    .bind(rank)
    .bind(char_id)
    .execute(&pool)
    .await
    .expect("ранг начертателя");
    pool.close().await;
}

async fn def_id(db_url: &str, uid: &str) -> String {
    let cfg = common::test_config(db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    let row: (String,) = sqlx::query_as("SELECT def_id FROM items WHERE uid = $1")
        .bind(uid)
        .fetch_one(&pool)
        .await
        .expect("def_id");
    pool.close().await;
    row.0
}

async fn sockets(db_url: &str, uid: &str) -> serde_json::Value {
    let cfg = common::test_config(db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    let row: (serde_json::Value,) = sqlx::query_as("SELECT sockets FROM items WHERE uid = $1")
        .bind(uid)
        .fetch_one(&pool)
        .await
        .expect("сокеты");
    pool.close().await;
    row.0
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

async fn craft(c: &mut ld2_test_kit::WsClient, recipe_id: &str) -> serde_json::Value {
    let seq = c
        .send(
            "cmd/craft.start",
            json!({ "recipe_id": recipe_id, "qty": 1 }),
        )
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "старт {recipe_id}: {ack}");
    let result = wait_craft(c).await;
    assert_eq!(result["payload"]["ok"], true, "{recipe_id}: {result}");
    result
}

#[tokio::test]
async fn scribe_crafts_runes_great_runes_words_and_dust() {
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
    give_gold(&mut c, 2000).await;
    let seq = c
        .send("cmd/craft.learn", json!({ "profession_id": "scribe" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "learn scribe");
    c.wait_event("evt/craft/profession").await;
    common::learn_all_recipes(&db_url, &char_id).await;
    // M104-fix: стол начертателя не требует инструмента — только профессию.

    // Руна 1 ранга: пергамент + чернила + эссенция.
    for id in ["parchment", "ink", "essence_q1"] {
        grant(&db_url, &char_id, id, 1).await;
    }
    let rune = craft(&mut c, "rec_rune_fire").await;
    let rune_uid = rune["payload"]["made"][0]["uid"].as_str().expect("uid");
    assert_eq!(def_id(&db_url, rune_uid).await, "rune_fire", "{rune}");

    // Великая руна — рецепт 4 ранга требует 4 ранга профессии.
    set_rank(&db_url, &char_id, 3).await;
    for id in ["rune_fire", "parchment_q4", "ink_q4", "essence_q4"] {
        grant(&db_url, &char_id, id, 1).await;
    }
    let seq = c
        .send(
            "cmd/craft.start",
            json!({ "recipe_id": "rec_great_rune_fire", "qty": 1 }),
        )
        .await;
    let low = c.ack(seq).await;
    assert_eq!(
        low["result"], "error",
        "ранг 3 не берёт великую руну: {low}"
    );

    set_rank(&db_url, &char_id, 5).await;
    let great = craft(&mut c, "rec_great_rune_fire").await;
    let great_uid = great["payload"]["made"][0]["uid"].as_str().expect("uid");
    assert_eq!(
        def_id(&db_url, great_uid).await,
        "rune_great_fire",
        "{great}"
    );

    // Слово 5 ранга: две руны + материалы q5; занимает 2 сокета.
    for id in [
        "rune_fire",
        "rune_flame_gust",
        "parchment_q5",
        "ink_q5",
        "essence_q5",
    ] {
        grant(&db_url, &char_id, id, 1).await;
    }
    let word = craft(&mut c, "rec_word_ember").await;
    let word_uid = word["payload"]["made"][0]["uid"]
        .as_str()
        .expect("uid слова")
        .to_string();
    let staff_uid = grant(&db_url, &char_id, "sword_champion", 1).await;
    let seq = c
        .send(
            "cmd/item.equip",
            json!({ "item_uid": staff_uid, "slot": "main_hand" }),
        )
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "надеть оружие: {ack}");
    let seq = c
        .send(
            "cmd/socket.insert",
            json!({ "staff_uid": staff_uid, "socket_index": 0, "rune_uid": word_uid }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "вставить слово");
    let slots = sockets(&db_url, &staff_uid).await;
    let owners: Vec<bool> = slots
        .as_array()
        .expect("массив сокетов")
        .iter()
        .filter(|s| s.get("def_id").and_then(|v| v.as_str()) == Some("word_ember"))
        .map(|s| {
            s["rune"]["word_owner"]
                .as_bool()
                .expect("word_owner в сокете")
        })
        .collect();
    assert_eq!(owners, vec![true, false], "слово заняло 2 сокета: {slots}");

    // Извлечение слова освобождает оба сокета и возвращает предмет.
    let seq = c
        .send(
            "cmd/socket.extract",
            json!({ "staff_uid": staff_uid, "socket_index": 1 }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "извлечь слово");
    let slots = sockets(&db_url, &staff_uid).await;
    assert!(
        slots
            .as_array()
            .expect("массив сокетов")
            .iter()
            .all(|s| s.get("rune").is_none_or(|r| r.is_null())),
        "после извлечения пусто: {slots}"
    );

    // Разбор: руна → рунная пыль.
    grant(&db_url, &char_id, "rune_fire", 1).await;
    let dust = craft(&mut c, "rec_disassemble_rune_fire").await;
    let dust_uid = dust["payload"]["made"][0]["uid"].as_str().expect("uid");
    assert_eq!(def_id(&db_url, dust_uid).await, "rune_dust", "{dust}");
}
