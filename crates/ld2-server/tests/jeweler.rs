//! M44: ювелирный вертикальный срез — крит q0→q1, перекрафт q1→q2,
//! артефакт «Лупа ювелира» повышает шанс качества только ювелирных
//! рецептов.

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

/// Выдать предмет напрямую в БД (обходим команды `/scenario give`).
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

async fn set_jeweler_progress(db_url: &str, char_id: &str, level: i32, rank: i32) {
    let cfg = common::test_config(db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    sqlx::query(
        "UPDATE character_professions SET level = $1, rank = $2, xp = 0 \
         WHERE character_id = $3 AND profession_id = 'jeweler'",
    )
    .bind(level)
    .bind(rank)
    .bind(char_id)
    .execute(&pool)
    .await
    .expect("уровень ювелира");
    pool.close().await;
}

async fn learn_jeweler(c: &mut ld2_test_kit::WsClient) {
    give_gold(c, 1000).await;
    let seq = c
        .send("cmd/craft.learn", json!({ "profession_id": "jeweler" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "learn jeweler");
    c.wait_event("evt/craft/profession").await;
}

/// Успешный крит: базовое кольцо сразу q1, затем перекрафт q1→q2.
#[tokio::test]
async fn jeweler_crits_and_recrafts_to_q2() {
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
    // Персонаж стартует в `l_village`, где стоит «Ювелирный стол».
    let (mut c, _login, char_id) = in_world(&server.ws).await;
    common::learn_all_recipes(&db_url, &char_id).await;
    learn_jeweler(&mut c).await;

    // M43: payload рецептов обогащён именами и шансом качества.
    let seq = c
        .send("cmd/craft.recipes", json!({ "profession": "jeweler" }))
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "recipes: {ack}");
    let recipes = ack["payload"]["recipes"].as_array().expect("recipes");
    let ring = recipes
        .iter()
        .find(|recipe| recipe["id"] == "rec_jewel_ring_copper")
        .expect("рецепт медного кольца");
    assert_eq!(ring["output"]["name"], "Медное кольцо", "{ring}");
    // M54e: карточка результата для тултипа в правой колонке окна.
    let detail = &ring["output"]["detail"];
    assert_eq!(detail["name"], "Медное кольцо", "{ring}");
    assert_eq!(detail["type"], "armor", "{ring}");
    assert_eq!(detail["rarity"], "common", "{ring}");
    assert!(detail["description"].is_string(), "{ring}");
    assert_eq!(ring["tool"]["name"], "Резец", "{ring}");
    assert!(
        ring["inputs"]
            .as_array()
            .is_some_and(|inputs| inputs.iter().any(|input| input["name"] == "Медный слиток")),
        "имя ингредиента: {ring}"
    );
    assert!(
        ring["quality_chance"]
            .as_f64()
            .is_some_and(|chance| chance > 0.0),
        "шанс качества: {ring}"
    );

    // q2-перекрафт: ранг 2 и 75-й уровень; бронза вместо олова.
    set_jeweler_progress(&db_url, &char_id, 75, 2).await;
    grant(&db_url, &char_id, "ingot_copper", 10).await;
    grant(&db_url, &char_id, "ingot_tin", 5).await;
    grant(&db_url, &char_id, "ingot_bronze", 5).await;
    grant(&db_url, &char_id, "gem_stone_str_1", 1).await;
    grant(&db_url, &char_id, "gem_stone_str_2", 1).await;
    grant(&db_url, &char_id, "tool_chisel", 1).await;

    let seq = c
        .send(
            "cmd/craft.start",
            json!({ "recipe_id": "rec_jewel_ring_copper", "qty": 1 }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "старт базового кольца");
    let result = wait_craft(&mut c).await;
    assert_eq!(result["payload"]["ok"], true, "{result}");
    let q1_uid = result["payload"]["made"][0]["uid"]
        .as_str()
        .expect("q1 uid")
        .to_string();
    let inv = inventory(&mut c).await;
    let q1 = inv
        .iter()
        .find(|item| item["uid"] == q1_uid)
        .expect("q1 в инвентаре");
    assert_eq!(q1["def_id"], "ring_copper_q1", "крит q0→q1: {q1}");
    assert_eq!(q1["quality"], 1, "quality q1: {q1}");

    let seq = c
        .send(
            "cmd/craft.start",
            json!({ "recipe_id": "rec_jewel_ring_copper_q2", "qty": 1 }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "старт перекрафта");
    let result = wait_craft(&mut c).await;
    assert_eq!(result["payload"]["ok"], true, "перекрафт: {result}");
    let q2_uid = result["payload"]["made"][0]["uid"]
        .as_str()
        .expect("q2 uid")
        .to_string();
    let inv = inventory(&mut c).await;
    let q2 = inv
        .iter()
        .find(|item| item["uid"] == q2_uid)
        .expect("q2 в инвентаре");
    assert_eq!(q2["def_id"], "ring_copper_q2", "q1→q2: {q2}");
    assert_eq!(q2["quality"], 2, "quality q2: {q2}");
    assert!(
        !inv.iter().any(|item| item["uid"] == q1_uid),
        "q1 израсходован: {inv:?}"
    );
}

/// Артефакт «Лупа ювелира» повышает шанс качества ювелирных рецептов,
/// а «Молот Палента» на ювелирку не влияет (артефакт — по профессии).
#[tokio::test]
async fn jeweler_artifact_raises_only_its_profession_chance() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let server = common::start_server_guarded(&db_url, |cfg| {
        cfg.gameplay.crafting.time_scale = 0.01;
    })
    .await;
    let (mut c, _login, char_id) = in_world(&server.ws).await;
    common::learn_all_recipes(&db_url, &char_id).await;
    learn_jeweler(&mut c).await;

    async fn chance(c: &mut ld2_test_kit::WsClient) -> f64 {
        let seq = c
            .send("cmd/craft.recipes", json!({ "profession": "jeweler" }))
            .await;
        let ack = c.ack(seq).await;
        assert_eq!(ack["result"], "ok", "recipes: {ack}");
        ack["payload"]["recipes"]
            .as_array()
            .expect("recipes")
            .iter()
            .find(|recipe| recipe["id"] == "rec_jewel_ring_copper")
            .and_then(|recipe| recipe["quality_chance"].as_f64())
            .expect("качество медного кольца")
    }

    let base = chance(&mut c).await;
    // Базовый шанс на ранге 1: 25 % (штрафа ранга нет).
    assert!((base - 0.25).abs() < 1e-9, "базовый шанс: {base}");

    // Чужой артефакт (молот кузнеца) ювелирке не помогает.
    grant(&db_url, &char_id, "artifact_palenta", 1).await;
    let inv = inventory(&mut c).await;
    let palenta_uid = inv
        .iter()
        .find(|item| item["def_id"] == "artifact_palenta")
        .expect("молот в инвентаре")["uid"]
        .as_str()
        .expect("uid")
        .to_string();
    let seq = c
        .send(
            "cmd/item.equip",
            json!({ "item_uid": palenta_uid, "slot": "artifact1" }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "надеть молот");
    let with_palenta = chance(&mut c).await;
    assert!(
        (with_palenta - base).abs() < 1e-9,
        "молот не влияет: {with_palenta} vs {base}"
    );

    // Своя лупа: ×1.5 → 37.5 %.
    grant(&db_url, &char_id, "artifact_loupe", 1).await;
    let seq = c
        .send("cmd/item.unequip", json!({ "slot": "artifact1" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "снять молот");
    let inv = inventory(&mut c).await;
    let loupe_uid = inv
        .iter()
        .find(|item| item["def_id"] == "artifact_loupe")
        .expect("лупа в инвентаре")["uid"]
        .as_str()
        .expect("uid")
        .to_string();
    let seq = c
        .send(
            "cmd/item.equip",
            json!({ "item_uid": loupe_uid, "slot": "artifact1" }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "надеть лупу");
    let with_loupe = chance(&mut c).await;
    assert!((with_loupe - 0.375).abs() < 1e-9, "лупа ×1.5: {with_loupe}");
}

/// Посох (2 руки) и жезл (1 рука): ювелир делает оба, оба — магическое
/// оружие; маг может надеть и посох, и жезл.
#[tokio::test]
async fn jeweler_makes_staff_and_wand() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let server = common::start_server_guarded(&db_url, |cfg| {
        cfg.gameplay.crafting.quality_chances = vec![0.0, 0.0, 0.0, 0.0];
        cfg.gameplay.crafting.time_scale = 0.01;
    })
    .await;
    let (mut c, _login, char_id) = common::in_world_profile(&server.ws, "mage").await;
    common::learn_all_recipes(&db_url, &char_id).await;
    learn_jeweler(&mut c).await;

    // Рецепты обеих линеек видны в списке, имена и инструмент — из контента.
    let seq = c
        .send("cmd/craft.recipes", json!({ "profession": "jeweler" }))
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "recipes: {ack}");
    let recipes = ack["payload"]["recipes"].as_array().expect("recipes");
    for (rec_id, name) in [
        ("rec_jewel_staff_copper", "Посох медной оправы"),
        ("rec_jewel_wand_copper", "Медный жезл"),
    ] {
        let recipe = recipes
            .iter()
            .find(|recipe| recipe["id"] == rec_id)
            .unwrap_or_else(|| panic!("нет рецепта {rec_id}"));
        assert_eq!(recipe["output"]["name"], name, "{rec_id}");
        assert_eq!(recipe["tool"]["name"], "Резец", "{rec_id}");
        assert!(
            recipe["inputs"]
                .as_array()
                .is_some_and(|inputs| inputs.iter().any(|input| input["name"] == "Дубовое бревно")),
            "{rec_id}: дерево в рецепте"
        );
    }

    grant(&db_url, &char_id, "wood_oak", 10).await;
    grant(&db_url, &char_id, "ingot_copper", 10).await;
    grant(&db_url, &char_id, "tool_chisel", 1).await;

    for (rec_id, def_id) in [
        ("rec_jewel_staff_copper", "staff_copper"),
        ("rec_jewel_wand_copper", "wand_copper"),
    ] {
        let seq = c
            .send("cmd/craft.start", json!({ "recipe_id": rec_id, "qty": 1 }))
            .await;
        assert_eq!(c.ack(seq).await["result"], "ok", "старт {rec_id}");
        let result = wait_craft(&mut c).await;
        assert_eq!(result["payload"]["ok"], true, "{rec_id}: {result}");
        let uid = result["payload"]["made"][0]["uid"]
            .as_str()
            .expect("uid выхода")
            .to_string();
        let inv = inventory(&mut c).await;
        let item = inv
            .iter()
            .find(|item| item["uid"] == uid)
            .unwrap_or_else(|| panic!("{rec_id}: выход в инвентаре"));
        assert_eq!(item["def_id"], def_id, "{rec_id}: выход");
    }

    // Маг надевает жезл (1 рука) и видит его в снапшоте.
    let inv = inventory(&mut c).await;
    let wand_uid = inv
        .iter()
        .find(|item| item["def_id"] == "wand_copper")
        .expect("жезл в инвентаре")["uid"]
        .as_str()
        .expect("uid")
        .to_string();
    let seq = c
        .send(
            "cmd/item.equip",
            json!({ "item_uid": wand_uid, "slot": "main_hand" }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "надеть жезл");
    let inv = inventory(&mut c).await;
    let wand = inv
        .iter()
        .find(|item| item["uid"] == wand_uid)
        .expect("жезл");
    assert_eq!(wand["type"], "wand", "тип жезла: {wand}");
    assert_eq!(wand["hands"], 1, "жезл — одна рука: {wand}");
    assert!(
        wand["stats"]["magic"]
            .as_i64()
            .is_some_and(|magic| magic > 0),
        "магия жезла: {wand}"
    );

    // Посох — двуручный: надевается в правую руку и освобождает левую
    // (в тесте левая пуста, проверяем сам факт надевания).
    let seq = c
        .send("cmd/item.unequip", json!({ "slot": "main_hand" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "снять жезл");
    let inv = inventory(&mut c).await;
    let staff_uid = inv
        .iter()
        .find(|item| item["def_id"] == "staff_copper")
        .expect("посох в инвентаре")["uid"]
        .as_str()
        .expect("uid")
        .to_string();
    let seq = c
        .send(
            "cmd/item.equip",
            json!({ "item_uid": staff_uid, "slot": "main_hand" }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "надеть посох");
    let inv = inventory(&mut c).await;
    let staff = inv
        .iter()
        .find(|item| item["uid"] == staff_uid)
        .expect("посох");
    assert_eq!(staff["type"], "staff", "тип посоха: {staff}");
    assert_eq!(staff["hands"], 2, "посох — две руки: {staff}");
}

/// M46b: простой ювелирный рецепт доступен сразу (без Ракса) и куётся
/// на ювелирном столе из слитка и сырого камня.
#[tokio::test]
async fn jeweler_simple_ring_is_available_from_start() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let server = common::start_server_guarded(&db_url, |cfg| {
        cfg.gameplay.crafting.time_scale = 0.01;
    })
    .await;
    let (mut c, _login, char_id) = in_world(&server.ws).await;
    common::learn_all_recipes(&db_url, &char_id).await;
    learn_jeweler(&mut c).await;

    let seq = c
        .send("cmd/craft.recipes", json!({ "profession": "jeweler" }))
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "список рецептов: {ack}");
    let recipes = ack["payload"]["recipes"]
        .as_array()
        .expect("recipes")
        .clone();
    let ring = recipes
        .iter()
        .find(|r| r["id"] == "rec_jewel_ring_tin")
        .unwrap_or_else(|| panic!("нет простого рецепта: {recipes:?}"));
    assert_eq!(ring["name"], "Оловянное кольцо", "{ring}");
    assert!(
        ring.get("learned_by_default").is_none(),
        "простой рецепт не требует изучения: {ring}"
    );

    grant(&db_url, &char_id, "ingot_tin", 1).await;
    grant(&db_url, &char_id, "raw_stone_dex", 1).await;
    grant(&db_url, &char_id, "tool_chisel", 1).await;
    let seq = c
        .send(
            "cmd/craft.start",
            json!({ "recipe_id": "rec_jewel_ring_tin", "qty": 1 }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "старт кольца");
    let result = wait_craft(&mut c).await;
    assert_eq!(result["payload"]["ok"], true, "крафт: {result}");
    let uid = result["payload"]["made"][0]["uid"]
        .as_str()
        .expect("uid кольца")
        .to_string();
    let inv = inventory(&mut c).await;
    let ring = inv
        .iter()
        .find(|item| item["uid"] == uid)
        .expect("кольцо в инвентаре");
    assert_eq!(ring["def_id"], "ring_tin", "{ring}");
}
