//! M42b: кузнечный вертикальный срез — крит q0→q1 и перекрафт q1→q2.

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

async fn move_to_forge(c: &mut ld2_test_kit::WsClient) {
    for exit in ["e_city", "e_east"] {
        let seq = c
            .send("cmd/location.move", json!({ "exit_id": exit }))
            .await;
        let ack = c.ack(seq).await;
        assert_eq!(ack["result"], "ok", "{exit}: {ack}");
    }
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

/// Выдать редкий рецепт напрямую (обходим покупку у Ракса).
async fn learn_recipe(db_url: &str, char_id: &str, recipe_id: &str) {
    let cfg = common::test_config(db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    ld2_server::db::craft::learn_recipe(&pool, char_id, recipe_id)
        .await
        .expect("recipe");
    pool.close().await;
}

async fn set_blacksmith_progress(db_url: &str, char_id: &str, level: i32, rank: i32) {
    let cfg = common::test_config(db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    sqlx::query(
        "UPDATE character_professions SET level = $1, rank = $2, xp = 0 \
         WHERE character_id = $3 AND profession_id = 'blacksmith'",
    )
    .bind(level)
    .bind(rank)
    .bind(char_id)
    .execute(&pool)
    .await
    .expect("уровень кузнеца");
    pool.close().await;
}

async fn learn_blacksmith(c: &mut ld2_test_kit::WsClient) {
    give_gold(c, 1000).await;
    let seq = c
        .send("cmd/craft.learn", json!({ "profession_id": "blacksmith" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "learn blacksmith");
    c.wait_event("evt/craft/profession").await;
}

/// Успешный крит: базовый меч сразу q1, затем перекрафт q1→q2.
#[tokio::test]
async fn blacksmith_crits_and_recrafts_to_q2() {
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
    learn_recipe(&db_url, &char_id, "rec_forge_sword_copper_q2").await;
    move_to_forge(&mut c).await;

    // M43: payload рецептов обогащён именами и шансом качества.
    let seq = c
        .send("cmd/craft.recipes", json!({ "profession": "blacksmith" }))
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "recipes: {ack}");
    let recipes = ack["payload"]["recipes"].as_array().expect("recipes");
    let sword = recipes
        .iter()
        .find(|recipe| recipe["id"] == "rec_forge_sword_copper")
        .expect("рецепт медного меча");
    assert_eq!(sword["output"]["name"], "Медный меч", "{sword}");
    assert!(
        sword["inputs"]
            .as_array()
            .is_some_and(|inputs| inputs.iter().any(|input| input["name"] == "Медный слиток")),
        "имя ингредиента: {sword}"
    );
    assert!(
        sword["quality_chance"]
            .as_f64()
            .is_some_and(|chance| chance > 0.0),
        "шанс качества: {sword}"
    );
    // M43e: цвет/опыт рецепта — на своём уровне 100 % и полный XP.
    assert_eq!(sword["xp"]["multiplier"], 1.0, "зелёный рецепт: {sword}");
    assert_eq!(sword["xp"]["effective"], sword["xp"]["profession"]);

    // q2-перекрафт: ранг 2 и 75-й уровень; бронза вместо меди.
    set_blacksmith_progress(&db_url, &char_id, 75, 3).await;
    grant(&db_url, &char_id, "ingot_copper", 45).await;
    grant(&db_url, &char_id, "ingot_bronze", 30).await;
    grant(&db_url, &char_id, "wood_oak", 10).await;
    grant(&db_url, &char_id, "leather_pad", 10).await;
    grant(&db_url, &char_id, "hammer", 1).await;
    grant(&db_url, &char_id, "gem_stone_damage_1", 1).await;
    grant(&db_url, &char_id, "gem_stone_damage_2", 1).await;

    let seq = c
        .send(
            "cmd/craft.start",
            json!({ "recipe_id": "rec_forge_sword_copper", "qty": 1 }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "старт базового меча");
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
    assert_eq!(q1["def_id"], "sword_copper_q1", "крит q0→q1: {q1}");
    assert_eq!(q1["quality"], 1, "quality q1: {q1}");

    let seq = c
        .send(
            "cmd/craft.start",
            json!({ "recipe_id": "rec_forge_sword_copper_q2", "qty": 1 }),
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
    assert_eq!(q2["def_id"], "sword_copper_q2", "q1→q2: {q2}");
    assert_eq!(q2["quality"], 2, "quality q2: {q2}");
    assert!(
        !inv.iter().any(|item| item["uid"] == q1_uid),
        "q1 израсходован: {inv:?}"
    );
}

/// Провал перекрафта уничтожает вещь и ресурсы.
#[tokio::test]
async fn blacksmith_recraft_failure_destroys_item() {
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
    set_blacksmith_progress(&db_url, &char_id, 75, 3).await;
    learn_recipe(&db_url, &char_id, "rec_forge_sword_copper_q2").await;
    move_to_forge(&mut c).await;

    grant(&db_url, &char_id, "sword_copper_q1", 1).await;
    grant(&db_url, &char_id, "ingot_bronze", 30).await;
    grant(&db_url, &char_id, "wood_oak", 1).await;
    grant(&db_url, &char_id, "leather_pad", 1).await;
    grant(&db_url, &char_id, "hammer", 1).await;
    grant(&db_url, &char_id, "gem_stone_damage_2", 1).await;

    let seq = c
        .send(
            "cmd/craft.start",
            json!({ "recipe_id": "rec_forge_sword_copper_q2", "qty": 1 }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "старт провала");
    let result = wait_craft(&mut c).await;
    assert_eq!(result["payload"]["ok"], false, "провал: {result}");
    assert!(result["payload"]["made"]
        .as_array()
        .is_some_and(Vec::is_empty));

    let inv = inventory(&mut c).await;
    assert!(
        !inv.iter().any(|item| item["def_id"] == "sword_copper_q1"),
        "q1 уничтожен: {inv:?}"
    );
    assert!(
        !inv.iter().any(|item| item["def_id"] == "sword_copper_q2"),
        "q2 не создан: {inv:?}"
    );
    let ingots: i64 = inv
        .iter()
        .filter(|item| item["def_id"] == "ingot_bronze")
        .filter_map(|item| item["qty"].as_i64())
        .sum();
    assert_eq!(ingots, 0, "бронза уничтожена: {inv:?}");
}

/// M43e: плавка и ковка — разные верстаки (Горн/Наковальня); плавке
/// нужны только руда и клещи, молот не требуется.
#[tokio::test]
async fn smelting_and_forging_use_separate_stations() {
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
    learn_blacksmith(&mut c).await;
    // M43e: на 80-м уровне медный рецепт уже «серый» — опыта 0.
    set_blacksmith_progress(&db_url, &char_id, 80, 1).await;
    move_to_forge(&mut c).await;

    // Горн показывает плавку, Наковальня — ковку.
    let seq = c
        .send(
            "cmd/craft.recipes",
            json!({ "profession": "blacksmith", "station": "smelter" }),
        )
        .await;
    let ack = c.ack(seq).await;
    let smelter = ack["payload"]["recipes"].as_array().expect("recipes");
    let smelt = smelter
        .iter()
        .find(|r| r["id"] == "rec_smelt_copper")
        .expect("плавка у Горна");
    assert_eq!(smelt["tool"]["name"], "Кузнечные клещи", "{smelt}");
    assert_eq!(smelt["xp"]["effective"], 0, "на 80-м опыта нет: {smelt}");
    assert_eq!(smelt["xp"]["multiplier"], 0.0, "серая цель: {smelt}");
    assert!(
        !smelter.iter().any(|r| r["id"] == "rec_forge_sword_copper"),
        "ковка не в Горне"
    );

    let seq = c
        .send(
            "cmd/craft.recipes",
            json!({ "profession": "blacksmith", "station": "anvil" }),
        )
        .await;
    let ack = c.ack(seq).await;
    let anvil = ack["payload"]["recipes"].as_array().expect("recipes");
    let sword = anvil
        .iter()
        .find(|r| r["id"] == "rec_forge_sword_copper")
        .expect("ковка у Наковальни");
    assert_eq!(sword["tool"]["name"], "Кузнечный молот", "{sword}");
    assert!(
        !anvil.iter().any(|r| r["id"] == "rec_smelt_copper"),
        "плавка не у Наковальни"
    );

    // Руда + клещи, без молота: слиток плавится.
    grant(&db_url, &char_id, "ore_copper", 4).await;
    grant(&db_url, &char_id, "tongs", 1).await;
    let seq = c
        .send(
            "cmd/craft.start",
            json!({ "recipe_id": "rec_smelt_copper", "qty": 1 }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "старт плавки");
    let result = wait_craft(&mut c).await;
    assert_eq!(result["payload"]["ok"], true, "{result}");
    let inv = inventory(&mut c).await;
    let ingots: i64 = inv
        .iter()
        .filter(|item| item["def_id"] == "ingot_copper")
        .filter_map(|item| item["qty"].as_i64())
        .sum();
    assert_eq!(ingots, 1, "медный слиток выплавлен: {inv:?}");
}

/// M43e: клещи можно выковать из руды до первого слитка — нет
/// замкнутого круга «клещи → слиток → клещи».
#[tokio::test]
async fn tongs_are_forged_from_ore_before_first_ingot() {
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
    learn_blacksmith(&mut c).await;
    move_to_forge(&mut c).await;

    // Молот — стартовый инструмент (продаётся у оружейника).
    grant(&db_url, &char_id, "hammer", 1).await;
    grant(&db_url, &char_id, "ore_copper", 2).await;
    let seq = c
        .send(
            "cmd/craft.start",
            json!({ "recipe_id": "rec_forge_tongs", "qty": 1 }),
        )
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "ковка клещей: {ack}");
    let result = wait_craft(&mut c).await;
    assert_eq!(result["payload"]["ok"], true, "{result}");
    let inv = inventory(&mut c).await;
    assert!(
        inv.iter().any(|item| item["def_id"] == "tongs"),
        "клещи выкованы из руды: {inv:?}"
    );

    // Теперь клещи есть — плавим первый слиток.
    grant(&db_url, &char_id, "ore_copper", 4).await;
    let seq = c
        .send(
            "cmd/craft.start",
            json!({ "recipe_id": "rec_smelt_copper", "qty": 1 }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "плавка с клещами");
    let result = wait_craft(&mut c).await;
    assert_eq!(result["payload"]["ok"], true, "{result}");
    let inv = inventory(&mut c).await;
    assert!(
        inv.iter().any(|item| item["def_id"] == "ingot_copper"),
        "слиток выплавлен: {inv:?}"
    );
}

/// M46: простые рецепты «для прокачки» доступны сразу (без Ракса и
/// свитков) и куются с первого уровня персонажа.
#[tokio::test]
async fn simple_recipes_are_available_from_start() {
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
    learn_blacksmith(&mut c).await;
    move_to_forge(&mut c).await;

    // Рецепт уже в списке: базовый, без покупки у тренера.
    let seq = c
        .send("cmd/craft.recipes", json!({ "profession": "blacksmith" }))
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "список рецептов: {ack}");
    let recipes = ack["payload"]["recipes"]
        .as_array()
        .expect("recipes")
        .clone();
    let dagger = recipes
        .iter()
        .find(|r| r["id"] == "rec_forge_dagger_copper")
        .unwrap_or_else(|| panic!("нет простого рецепта: {recipes:?}"));
    assert_eq!(dagger["name"], "Медный кинжал", "{dagger}");
    // `learned_by_default: true` — дефолт и в JSON не сериализуется.
    assert!(
        dagger.get("learned_by_default").is_none(),
        "простой рецепт не требует изучения: {dagger}"
    );

    // Куётся из двух слитков меди и дуба — дёшево и сразу.
    grant(&db_url, &char_id, "ingot_copper", 2).await;
    grant(&db_url, &char_id, "wood_oak", 1).await;
    grant(&db_url, &char_id, "hammer", 1).await;
    let seq = c
        .send(
            "cmd/craft.start",
            json!({ "recipe_id": "rec_forge_dagger_copper", "qty": 1 }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "старт кинжала");
    let result = wait_craft(&mut c).await;
    assert_eq!(result["payload"]["ok"], true, "крафт: {result}");
    let uid = result["payload"]["made"][0]["uid"]
        .as_str()
        .expect("uid кинжала")
        .to_string();
    let inv = inventory(&mut c).await;
    let dagger = inv
        .iter()
        .find(|item| item["uid"] == uid)
        .expect("кинжал в инвентаре");
    assert_eq!(dagger["def_id"], "dagger_copper", "{dagger}");
    // quality 0 в снапшоте не сериализуется (дефолт).
    assert!(
        dagger.get("quality").is_none(),
        "простой рецепт без крита: {dagger}"
    );
}
