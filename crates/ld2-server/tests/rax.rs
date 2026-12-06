//! M43e: Ракс <Кузнец> — рецепты у тренера, свитки и цепочка поручений.

mod common;

use common::in_world;
use serde_json::json;

/// Общие поручения живут в БД между тестами — сериализуем и чистим.
static ERRANDS: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn clear_cooldowns(db_url: &str) {
    let cfg = common::test_config(db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    sqlx::query("DELETE FROM quest_cooldowns")
        .execute(&pool)
        .await
        .expect("clear cooldowns");
    pool.close().await;
}

async fn expire_quest(db_url: &str, quest_id: &str) {
    let cfg = common::test_config(db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    sqlx::query(
        "UPDATE quest_cooldowns SET until = now() - INTERVAL '1 second' WHERE quest_id = $1",
    )
    .bind(quest_id)
    .execute(&pool)
    .await
    .expect("expire quest");
    pool.close().await;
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

async fn give_gold(c: &mut ld2_test_kit::WsClient, amount: i64) {
    let seq = c
        .send(
            "cmd/chat.send",
            json!({ "channel": "system", "text": format!("/scenario gold {amount}") }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok");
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

async fn move_to_city(c: &mut ld2_test_kit::WsClient) {
    let seq = c
        .send("cmd/location.move", json!({ "exit_id": "e_west" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "на центральную улицу");
}

async fn set_prof(db_url: &str, char_id: &str, profession: &str, level: i32, rank: i32) {
    let cfg = common::test_config(db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    sqlx::query(
        "UPDATE character_professions SET level = $1, rank = $2, xp = 0 \
         WHERE character_id = $3 AND profession_id = $4",
    )
    .bind(level)
    .bind(rank)
    .bind(char_id)
    .bind(profession)
    .execute(&pool)
    .await
    .expect("прогресс профессии");
    pool.close().await;
}

async fn set_quest_done(db_url: &str, char_id: &str, quest: &str) {
    let cfg = common::test_config(db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    sqlx::query(
        "INSERT INTO character_quests (character_id, quest_id, state, progress) \
         VALUES ($1, $2, 'done', '[]') \
         ON CONFLICT (character_id, quest_id) DO UPDATE SET state = 'done'",
    )
    .bind(char_id)
    .bind(quest)
    .execute(&pool)
    .await
    .expect("квест сдан");
    pool.close().await;
}

async fn set_quest_turn_in(db_url: &str, char_id: &str, quest: &str) {
    let cfg = common::test_config(db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    sqlx::query(
        "INSERT INTO character_quests (character_id, quest_id, state, progress) \
         VALUES ($1, $2, 'turn_in', '[]') \
         ON CONFLICT (character_id, quest_id) DO UPDATE SET state = 'turn_in'",
    )
    .bind(char_id)
    .bind(quest)
    .execute(&pool)
    .await
    .expect("квест к сдаче");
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

async fn talk(c: &mut ld2_test_kit::WsClient, entity: &str) -> serde_json::Value {
    let seq = c.send("cmd/npc.talk", json!({ "entity_id": entity })).await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "talk {entity}: {ack}");
    ack["payload"].clone()
}

async fn reply(
    c: &mut ld2_test_kit::WsClient,
    entity: &str,
    node: &str,
    reply: &str,
) -> serde_json::Value {
    let seq = c
        .send(
            "cmd/npc.reply",
            json!({ "entity_id": entity, "node_id": node, "reply_id": reply }),
        )
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "reply {reply}: {ack}");
    ack["payload"].clone()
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

fn has_item(inv: &[serde_json::Value], def_id: &str) -> bool {
    inv.iter().any(|item| item["def_id"] == def_id)
}

#[tokio::test]
async fn recipe_scrolls_teach_and_trainer_teaches_for_gold() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let _guard = ERRANDS.lock().await;
    let ws = common::start_ws_server(&db_url).await;
    let (mut c, _login, char_id) = in_world(&ws).await;
    move_to_forge(&mut c).await;
    learn_blacksmith(&mut c).await;

    // M101: рецепт по рангу, но выше уровня профессии, мастер не учит и
    // не показывает в обучении (как крафт: зазор до 24 уровней).
    let payload = talk(&mut c, "npc_rax").await;
    let offers = payload["recipes"].as_array().expect("trainer recipes");
    assert!(
        !offers
            .iter()
            .any(|r| r["id"] == "rec_forge_sword_iron_short"),
        "рецепт уровня 50 скрыт при уровне 1: {offers:?}"
    );
    let seq = c
        .send(
            "cmd/craft.learn_recipe",
            json!({ "recipe_id": "rec_forge_sword_iron_short" }),
        )
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "error", "выше уровня не учат: {ack}");
    assert_eq!(ack["error"]["code"], "E_LEVEL_REQUIRED", "{ack}");
    set_prof(&db_url, &char_id, "blacksmith", 50, 1).await;
    let payload = talk(&mut c, "npc_rax").await;
    let offers = payload["recipes"].as_array().expect("trainer recipes");
    assert!(
        offers
            .iter()
            .any(|r| r["id"] == "rec_forge_sword_iron_short"),
        "рецепт уровня 50 показан при уровне 50: {offers:?}"
    );

    // M100: без свитка рецепт скрыт.
    let seq = c
        .send("cmd/craft.recipes", json!({ "profession": "blacksmith" }))
        .await;
    let ack = c.ack(seq).await;
    let recipes = ack["payload"]["recipes"].as_array().expect("recipes");
    assert!(
        !recipes.iter().any(|r| r["id"] == "rec_forge_hammer"),
        "молот скрыт до свитка"
    );

    // M101: мастер профессии учит рецепту за золото — без свитка.
    let payload = talk(&mut c, "npc_rax").await;
    let offers = payload["recipes"].as_array().expect("trainer recipes");
    let offer = offers
        .iter()
        .find(|r| r["id"] == "rec_forge_sword_copper")
        .unwrap_or_else(|| panic!("меч в обучении: {offers:?}"));
    assert_eq!(offer["gold"], 150, "цена обучения мечу");
    assert_eq!(offer["learned"], false);
    let seq = c
        .send(
            "cmd/craft.learn_recipe",
            json!({ "recipe_id": "rec_forge_sword_copper" }),
        )
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "мастер учит: {ack}");
    c.wait_event("evt/craft/recipe_learned").await;

    // M101: изученные рецепты — внизу списка обучения.
    let payload = talk(&mut c, "npc_rax").await;
    let offers = payload["recipes"].as_array().expect("trainer recipes");
    assert!(
        offers.iter().any(|r| r["learned"] == true),
        "меч изучен: {offers:?}"
    );
    let mut seen_learned = false;
    let mut prev_rank = 0;
    let mut prev_learned = false;
    for offer in offers {
        let learned = offer["learned"] == true;
        let rank = offer["rank"].as_i64().unwrap_or(0);
        assert!(
            learned || !seen_learned,
            "изученный рецепт не выше невыученного: {offers:?}"
        );
        if learned == prev_learned {
            assert!(
                rank >= prev_rank,
                "рецепты внутри группы — по возрастанию ранга: {offers:?}"
            );
        }
        if learned {
            seen_learned = true;
        }
        prev_learned = learned;
        prev_rank = rank;
    }
    let seq = c
        .send("cmd/craft.recipes", json!({ "profession": "blacksmith" }))
        .await;
    let ack = c.ack(seq).await;
    assert!(
        ack["payload"]["recipes"]
            .as_array()
            .expect("recipes")
            .iter()
            .any(|r| r["id"] == "rec_forge_sword_copper"),
        "рецепт выучен у мастера"
    );
    // Повторно — без оплаты и ошибки.
    let seq = c
        .send(
            "cmd/craft.learn_recipe",
            json!({ "recipe_id": "rec_forge_sword_copper" }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "идемпотентно");

    // Свиток учит рецепт и расходуется.
    grant(&db_url, &char_id, "scroll_recipe_forge_hammer", 1).await;
    let inv = inventory(&mut c).await;
    let scroll = inv
        .iter()
        .find(|i| i["def_id"] == "scroll_recipe_forge_hammer")
        .expect("свиток выдан");
    let uid = scroll["uid"].as_str().expect("uid").to_string();
    let seq = c.send("cmd/item.use", json!({ "item_uid": uid })).await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "use scroll: {ack}");
    c.wait_event("evt/craft/recipe_learned").await;
    let inv = inventory(&mut c).await;
    assert!(
        !has_item(&inv, "scroll_recipe_forge_hammer"),
        "свиток списан"
    );
    let seq = c
        .send("cmd/craft.recipes", json!({ "profession": "blacksmith" }))
        .await;
    let ack = c.ack(seq).await;
    assert!(
        ack["payload"]["recipes"]
            .as_array()
            .expect("recipes")
            .iter()
            .any(|r| r["id"] == "rec_forge_hammer"),
        "рецепт появился после свитка"
    );

    // Повторный свиток уже известного рецепта — сообщение, без списания.
    grant(&db_url, &char_id, "scroll_recipe_forge_hammer", 1).await;
    let inv = inventory(&mut c).await;
    let scroll = inv
        .iter()
        .find(|i| i["def_id"] == "scroll_recipe_forge_hammer")
        .expect("свиток выдан");
    let uid = scroll["uid"].as_str().expect("uid").to_string();
    let seq = c.send("cmd/item.use", json!({ "item_uid": uid })).await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "повторный свиток: {ack}");
    let inv = inventory(&mut c).await;
    assert!(
        has_item(&inv, "scroll_recipe_forge_hammer"),
        "уже изученный свиток не тратится"
    );

    // Свиток q4-перекрафта учит рецепт ранга 4.
    set_prof(&db_url, &char_id, "blacksmith", 150, 4).await;
    grant(&db_url, &char_id, "scroll_forge_sword_q4", 1).await;
    let inv = inventory(&mut c).await;
    let scroll = inv
        .iter()
        .find(|i| i["def_id"] == "scroll_forge_sword_q4")
        .expect("свиток выдан");
    let uid = scroll["uid"].as_str().expect("uid").to_string();
    let seq = c.send("cmd/item.use", json!({ "item_uid": uid })).await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "use scroll q4: {ack}");
    c.wait_event("evt/craft/recipe_learned").await;
    let inv = inventory(&mut c).await;
    assert!(!has_item(&inv, "scroll_forge_sword_q4"), "свиток списан");
    let seq = c
        .send("cmd/craft.recipes", json!({ "profession": "blacksmith" }))
        .await;
    let ack = c.ack(seq).await;
    assert!(
        ack["payload"]["recipes"]
            .as_array()
            .expect("recipes")
            .iter()
            .any(|r| r["id"] == "rec_forge_sword_copper_q4"),
        "q4-рецепт изучен свитком"
    );
}

#[tokio::test]
async fn shared_errand_cooldown_and_profession_xp() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let _guard = ERRANDS.lock().await;
    clear_cooldowns(&db_url).await;
    let ws = common::start_ws_server(&db_url).await;
    let (mut a, _login_a, _char_a) = in_world(&ws).await;
    common::learn_all_recipes(&db_url, &_char_a).await;
    move_to_forge(&mut a).await;
    learn_blacksmith(&mut a).await;

    // A берёт общее поручение — B получает кулдаун.
    let seq = a
        .send("cmd/quest.accept", json!({ "quest_id": "q_rax_ore" }))
        .await;
    assert_eq!(a.ack(seq).await["result"], "ok", "A accept");

    let (mut b, _login_b, _char_b) = in_world(&ws).await;
    common::learn_all_recipes(&db_url, &_char_b).await;
    let seq = b
        .send("cmd/quest.accept", json!({ "quest_id": "q_rax_ore" }))
        .await;
    let ack = b.ack(seq).await;
    assert_eq!(ack["error"]["code"], "E_COOLDOWN", "B ждёт: {ack}");

    // A приносит руду и сдаёт — опыт профессии.
    grant(&db_url, &_char_a, "ore_copper", 20).await;
    let seq = a.send("cmd/quest.list", json!({})).await;
    let ack = a.ack(seq).await;
    let quest = ack["payload"]["quests"]
        .as_array()
        .expect("quests")
        .iter()
        .find(|q| q["id"] == "q_rax_ore")
        .expect("q_rax_ore");
    assert_eq!(quest["state"], "turn_in", "руда собрана: {quest}");
    let seq = a
        .send("cmd/quest.turn_in", json!({ "quest_id": "q_rax_ore" }))
        .await;
    assert_eq!(a.ack(seq).await["result"], "ok", "A turn in");
    let prof = a.wait_event("evt/craft/profession").await;
    assert_eq!(prof["payload"]["profession"]["id"], "blacksmith");
    assert_eq!(prof["payload"]["gain"], 80, "опыт поручения");
}

/// M43e: поручение на 20 руды сдаётся репликой у Ракса; состояние
/// `turn_in` пересчитывается прямо перед диалогом (без журнала).
#[tokio::test]
async fn rax_ore_errand_turns_in_by_dialog_reply() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let _guard = ERRANDS.lock().await;
    clear_cooldowns(&db_url).await;
    let ws = common::start_ws_server(&db_url).await;
    let (mut c, _login, char_id) = in_world(&ws).await;
    common::learn_all_recipes(&db_url, &char_id).await;
    move_to_forge(&mut c).await;
    learn_blacksmith(&mut c).await;

    let seq = c
        .send("cmd/quest.accept", json!({ "quest_id": "q_rax_ore" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "взял руду");
    grant(&db_url, &char_id, "ore_copper", 20).await;

    // Без `cmd/quest.list`: диалог сам видит 20 руды и предлагает сдачу.
    let payload = talk(&mut c, "npc_rax").await;
    assert!(
        payload["node"]["replies"]
            .as_array()
            .expect("replies")
            .iter()
            .any(|r| r["id"] == "r_ore_done"),
        "реплика сдачи руды: {payload}"
    );
    let payload = reply(&mut c, "npc_rax", "l_hello", "r_ore_done").await;
    assert_eq!(payload["node"]["id"], "l_ore_done", "руда принята");

    // Событие профессии приходит следом за ack; resync его не должен съесть.
    let prof = c.wait_event("evt/craft/profession").await;
    assert_eq!(prof["payload"]["profession"]["id"], "blacksmith");
    assert_eq!(prof["payload"]["gain"], 80, "награда поручения");
    let inv = inventory(&mut c).await;
    let ore: i64 = inv
        .iter()
        .filter(|item| item["def_id"] == "ore_copper")
        .filter_map(|item| item["qty"].as_i64())
        .sum();
    assert_eq!(ore, 0, "руда списана: {inv:?}");
}

/// M43e: общее поручение можно взять заново после кулдауна —
/// запись «done» не блокирует его навсегда.
#[tokio::test]
async fn shared_errand_repeats_after_cooldown() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let _guard = ERRANDS.lock().await;
    clear_cooldowns(&db_url).await;
    let ws = common::start_ws_server(&db_url).await;
    let (mut c, _login, char_id) = in_world(&ws).await;
    common::learn_all_recipes(&db_url, &char_id).await;
    move_to_forge(&mut c).await;
    learn_blacksmith(&mut c).await;

    let seq = c
        .send("cmd/quest.accept", json!({ "quest_id": "q_rax_ore" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "первый раз");
    grant(&db_url, &char_id, "ore_copper", 20).await;
    let payload = reply(&mut c, "npc_rax", "l_hello", "r_ore_done").await;
    assert_eq!(payload["node"]["id"], "l_ore_done");
    c.wait_event("evt/craft/profession").await;

    // Кулдаун общего поручения истёк — оно снова доступно, хотя
    // character_quests всё ещё хранит state=done.
    expire_quest(&db_url, "q_rax_ore").await;
    let _ = talk(&mut c, "npc_rax").await;
    let payload = reply(&mut c, "npc_rax", "l_hello", "r_work").await;
    assert_eq!(payload["node"]["id"], "l_work");
    assert!(
        payload["node"]["replies"]
            .as_array()
            .expect("replies")
            .iter()
            .any(|r| r["id"] == "r_ore"),
        "поручение снова доступно: {payload}"
    );
    let payload = reply(&mut c, "npc_rax", "l_work", "r_ore").await;
    assert_eq!(payload["node"]["id"], "l_ore_ask");
    let payload = reply(&mut c, "npc_rax", "l_ore_ask", "r_ore_accept").await;
    assert_eq!(payload["node"]["id"], "l_ore_taken", "взято повторно");
}

/// Повторный цикл замка: прошлая сдача q_lock_return (state=done) не
/// мешает забрать починенный замок в новом цикле.
#[tokio::test]
async fn lock_return_can_be_taken_again_after_done() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let _guard = ERRANDS.lock().await;
    clear_cooldowns(&db_url).await;
    let ws = common::start_ws_server(&db_url).await;
    let (mut c, _login, char_id) = in_world(&ws).await;
    common::learn_all_recipes(&db_url, &char_id).await;
    move_to_forge(&mut c).await;
    set_quest_done(&db_url, &char_id, "q_lock_return").await;

    let payload = talk(&mut c, "npc_rax").await;
    assert!(
        payload["node"]["replies"]
            .as_array()
            .expect("replies")
            .iter()
            .any(|r| r["id"] == "r_lock_ready"),
        "замок снова доступен: {payload}"
    );
    let payload = reply(&mut c, "npc_rax", "l_hello", "r_lock_ready").await;
    assert_eq!(payload["node"]["id"], "l_lock_ready");
    let payload = reply(&mut c, "npc_rax", "l_lock_ready", "r_lock_take").await;
    assert_eq!(payload["node"]["id"], "l_lock_taken");
    let inv = inventory(&mut c).await;
    assert!(has_item(&inv, "repaired_lock"), "замок выдан повторно");
}

#[tokio::test]
async fn lock_chain_repairs_and_returns() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let _guard = ERRANDS.lock().await;
    clear_cooldowns(&db_url).await;
    let ws = common::start_ws_server(&db_url).await;
    let (mut c, _login, char_id) = in_world(&ws).await;
    common::learn_all_recipes(&db_url, &char_id).await;

    // Словен выдаёт сломанный замок после реплики.
    let seq = c
        .send("cmd/location.move", json!({ "exit_id": "e_city" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "в город");
    let payload = talk(&mut c, "npc_sloven").await;
    assert_eq!(payload["node"]["id"], "l_hello");
    let payload = reply(&mut c, "npc_sloven", "l_hello", "r_lock").await;
    assert_eq!(payload["node"]["id"], "l_lock_ask", "заказ на замок");
    let payload = reply(&mut c, "npc_sloven", "l_lock_ask", "r_lock_accept").await;
    assert_eq!(payload["node"]["id"], "l_lock_taken", "поручение взято");
    let added = c.wait_event("evt/item/added").await;
    assert_eq!(
        added["payload"]["item"]["def_id"], "broken_lock",
        "событие выдачи замка: {added}"
    );
    let inv = inventory(&mut c).await;
    assert!(has_item(&inv, "broken_lock"), "сломанный замок выдан");

    // Ракс принимает замок в починку (из города — на восток в кузницу).
    let seq = c
        .send("cmd/location.move", json!({ "exit_id": "e_east" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "в кузницу");
    let payload = talk(&mut c, "npc_rax").await;
    assert!(
        payload["node"]["replies"]
            .as_array()
            .expect("replies")
            .iter()
            .any(|r| r["id"] == "r_lock_give"),
        "реплика сдачи"
    );
    let payload = reply(&mut c, "npc_rax", "l_hello", "r_lock_give").await;
    assert_eq!(payload["node"]["id"], "l_lock_give_thanks");
    let inv = inventory(&mut c).await;
    assert!(!has_item(&inv, "broken_lock"), "замок у Ракса");

    // 30 минут ещё не прошло — «замок в работе», готового предложения нет.
    let payload = talk(&mut c, "npc_rax").await;
    let replies = payload["node"]["replies"].as_array().expect("replies");
    assert!(
        replies.iter().any(|r| r["id"] == "r_lock_wait"),
        "реплика ожидания: {replies:?}"
    );
    assert!(
        !replies.iter().any(|r| r["id"] == "r_lock_ready"),
        "замок ещё не готов"
    );
    // M43e: у исполнителя виден общий прогресс-бар заказа.
    let orders = payload["orders"].as_array().expect("orders");
    let order = orders
        .iter()
        .find(|o| o["quest_id"] == "q_lock_return")
        .expect("заказ в работе");
    assert!(
        order["until_ms"].as_i64() > order["started_ms"].as_i64(),
        "интервал заказа: {order}"
    );
    // Заказ общий: другой игрок у Ракса тоже видит прогресс.
    let (mut other, _login_other, _char_other) = in_world(&ws).await;
    common::learn_all_recipes(&db_url, &_char_other).await;
    move_to_forge(&mut other).await;
    let payload = talk(&mut other, "npc_rax").await;
    assert!(
        payload["orders"]
            .as_array()
            .expect("orders")
            .iter()
            .any(|o| o["quest_id"] == "q_lock_return"),
        "чужой видит заказ: {payload}"
    );

    // Прошло 30 минут — Ракс отдаёт починенный замок.
    expire_quest(&db_url, "q_lock_return").await;
    let payload = talk(&mut c, "npc_rax").await;
    let replies = payload["node"]["replies"].as_array().expect("replies");
    assert!(
        replies.iter().any(|r| r["id"] == "r_lock_ready"),
        "замок готов: {replies:?}"
    );
    let payload = reply(&mut c, "npc_rax", "l_hello", "r_lock_ready").await;
    assert_eq!(payload["node"]["id"], "l_lock_ready", "узел выдачи");
    let payload = reply(&mut c, "npc_rax", "l_lock_ready", "r_lock_take").await;
    assert_eq!(payload["node"]["id"], "l_lock_taken", "замок забран");
    let inv = inventory(&mut c).await;
    assert!(has_item(&inv, "repaired_lock"), "починенный замок выдан");
    // Заказ забрал один игрок — второму он больше не предлагается.
    let payload = talk(&mut other, "npc_rax").await;
    let replies = payload["node"]["replies"].as_array().expect("replies");
    assert!(
        !replies.iter().any(|r| r["id"] == "r_lock_ready"),
        "второй игрок не забирает тот же заказ: {replies:?}"
    );

    // Возврат Словену — замок исчезает, опыт приходит.
    move_to_city(&mut c).await;
    let payload = talk(&mut c, "npc_sloven").await;
    assert!(
        payload["node"]["replies"]
            .as_array()
            .expect("replies")
            .iter()
            .any(|r| r["id"] == "r_lock_return"),
        "реплика возврата"
    );
    let payload = reply(&mut c, "npc_sloven", "l_hello", "r_lock_return").await;
    assert_eq!(payload["node"]["id"], "l_lock_thanks");
    let inv = inventory(&mut c).await;
    assert!(!has_item(&inv, "repaired_lock"), "замок сдан");

    // Цепочка завершена; персонаж не получает «выполненное поручение»
    // в клиентскую вкладку (shared), но серверный state — done.
    let cfg = common::test_config(&db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    let states: Vec<(String, String)> = sqlx::query_as(
        "SELECT quest_id, state FROM character_quests \
         WHERE character_id = $1 AND quest_id IN ('q_lock_give','q_lock_return') \
         ORDER BY quest_id",
    )
    .bind(&char_id)
    .fetch_all(&pool)
    .await
    .expect("states");
    pool.close().await;
    assert_eq!(
        states,
        vec![
            ("q_lock_give".to_string(), "done".to_string()),
            ("q_lock_return".to_string(), "done".to_string())
        ],
        "цепочка завершена"
    );
}

#[tokio::test]
async fn rank_quest_gates_gold_rank_up() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let _guard = ERRANDS.lock().await;
    let ws = common::start_ws_server(&db_url).await;
    let (mut c, _login, char_id) = in_world(&ws).await;
    common::learn_all_recipes(&db_url, &char_id).await;
    move_to_forge(&mut c).await;
    learn_blacksmith(&mut c).await;
    set_prof(&db_url, &char_id, "blacksmith", 50, 1).await;

    // Уровень набран, но квест на ранг не сдан — золото не спасает.
    let seq = c
        .send(
            "cmd/craft.rank_up",
            json!({ "profession_id": "blacksmith" }),
        )
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(
        ack["error"]["code"], "E_LEVEL_REQUIRED",
        "нужен квест: {ack}"
    );
    assert!(
        ack["error"]["message"]
            .as_str()
            .is_some_and(|m| m.contains("поручение")),
        "подсказка про поручение: {ack}"
    );

    // Сданный квест открывает покупку ранга за золото.
    set_quest_done(&db_url, &char_id, "q_blacksmith_rank_2").await;
    let seq = c
        .send(
            "cmd/craft.rank_up",
            json!({ "profession_id": "blacksmith" }),
        )
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "ранг после квеста: {ack}");
    assert_eq!(ack["payload"]["profession"]["rank"], 2);
}

#[tokio::test]
async fn rank_quests_accept_by_dialog_reply() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let _guard = ERRANDS.lock().await;
    let ws = common::start_ws_server(&db_url).await;
    let (mut c, _login, _char_id) = in_world(&ws).await;
    common::learn_all_recipes(&db_url, &_char_id).await;
    move_to_forge(&mut c).await;

    // Ракс → «Что нужно для повышения ранга?» → испытание → «Берусь».
    let payload = talk(&mut c, "npc_rax").await;
    assert!(
        payload["node"]["replies"]
            .as_array()
            .expect("replies")
            .iter()
            .any(|r| r["id"] == "r_rank"),
        "вход в испытания"
    );
    let payload = reply(&mut c, "npc_rax", "l_hello", "r_rank").await;
    assert_eq!(payload["node"]["id"], "l_rank");
    let payload = reply(&mut c, "npc_rax", "l_rank", "r_rank_2").await;
    assert_eq!(payload["node"]["id"], "l_rank_2_ask", "описание испытания");
    let payload = reply(&mut c, "npc_rax", "l_rank_2_ask", "r_rank_2_accept").await;
    assert_eq!(
        payload["node"]["id"], "l_rank_2_taken",
        "квест взят репликой"
    );

    let seq = c.send("cmd/quest.list", json!({})).await;
    let ack = c.ack(seq).await;
    let quest = ack["payload"]["quests"]
        .as_array()
        .expect("quests")
        .iter()
        .find(|q| q["id"] == "q_blacksmith_rank_2")
        .expect("rank quest");
    assert_eq!(quest["state"], "active");
}

#[tokio::test]
async fn palent_chain_grants_artifact_and_doubles_chance() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let _guard = ERRANDS.lock().await;
    let server = common::start_server_guarded(&db_url, |cfg| {
        cfg.gameplay.crafting.time_scale = 0.01;
    })
    .await;
    let (mut c, _login, char_id) = in_world(&server.ws).await;
    common::learn_all_recipes(&db_url, &char_id).await;
    move_to_forge(&mut c).await;
    learn_blacksmith(&mut c).await;

    // Первый квест Палента — через реплику.
    let payload = talk(&mut c, "npc_palent").await;
    assert_eq!(payload["node"]["id"], "l_hello");
    let payload = reply(&mut c, "npc_palent", "l_hello", "r_work").await;
    assert_eq!(payload["node"]["id"], "l_work");
    let payload = reply(&mut c, "npc_palent", "l_work", "r_quest1").await;
    assert_eq!(payload["node"]["id"], "l_palent_1_ask");
    let payload = reply(&mut c, "npc_palent", "l_palent_1_ask", "r_palent_1_accept").await;
    assert_eq!(payload["node"]["id"], "l_palent_1_taken");

    grant(&db_url, &char_id, "ore_copper", 20).await;
    let seq = c.send("cmd/quest.list", json!({})).await;
    let ack = c.ack(seq).await;
    assert_eq!(
        ack["payload"]["quests"]
            .as_array()
            .expect("quests")
            .iter()
            .find(|q| q["id"] == "q_palent_ore")
            .expect("ore quest")["state"],
        "turn_in"
    );
    let seq = c
        .send("cmd/quest.turn_in", json!({ "quest_id": "q_palent_ore" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "сдача руды");

    // Слитки.
    let seq = c
        .send("cmd/quest.accept", json!({ "quest_id": "q_palent_ingots" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "приём слитков");
    grant(&db_url, &char_id, "ingot_copper", 10).await;
    let seq = c.send("cmd/quest.list", json!({})).await;
    assert_eq!(c.ack(seq).await["result"], "ok", "журнал после слитков");
    let seq = c
        .send(
            "cmd/quest.turn_in",
            json!({ "quest_id": "q_palent_ingots" }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "сдача слитков");

    // Первая ковка — через очередь.
    let seq = c
        .send(
            "cmd/quest.accept",
            json!({ "quest_id": "q_palent_first_forge" }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "приём ковки");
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
    assert_eq!(c.ack(seq).await["result"], "ok", "очередь ковки");
    c.wait_event("evt/craft/result").await;
    // Очередь обновляет цель craft уже после result — ждём событие квеста.
    c.wait_event("evt/quest/updated").await;
    let seq = c.send("cmd/quest.list", json!({})).await;
    let ack = c.ack(seq).await;
    assert_eq!(
        ack["payload"]["quests"]
            .as_array()
            .expect("quests")
            .iter()
            .find(|q| q["id"] == "q_palent_first_forge")
            .expect("forge quest")["state"],
        "turn_in"
    );
    let seq = c
        .send(
            "cmd/quest.turn_in",
            json!({ "quest_id": "q_palent_first_forge" }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "сдача ковки");

    // Финал: Белый волк (для теста — сразу «к сдаче»), награда-артефакт.
    let seq = c
        .send(
            "cmd/quest.accept",
            json!({ "quest_id": "q_palent_white_wolf" }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "приём финала");
    set_quest_turn_in(&db_url, &char_id, "q_palent_white_wolf").await;
    let seq = c
        .send(
            "cmd/quest.turn_in",
            json!({ "quest_id": "q_palent_white_wolf" }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "сдача финала");
    let inv = inventory(&mut c).await;
    let artifact = inv
        .iter()
        .find(|item| item["def_id"] == "artifact_palenta")
        .expect("Молот Палента выдан");
    let uid = artifact["uid"].as_str().expect("uid").to_string();
    assert_eq!(artifact["slot"], "artifact", "слот артефакта");

    // До надевания шанс базовый 25%, после — ×1.5.
    let chance = |ack: &serde_json::Value| {
        ack["payload"]["recipes"]
            .as_array()
            .expect("recipes")
            .iter()
            .find(|r| r["id"] == "rec_forge_sword_copper")
            .and_then(|r| r["quality_chance"].as_f64())
            .expect("шанс")
    };
    let seq = c
        .send(
            "cmd/craft.recipes",
            json!({ "profession": "blacksmith", "station": "anvil" }),
        )
        .await;
    let before = chance(&c.ack(seq).await);
    let seq = c
        .send(
            "cmd/item.equip",
            json!({ "item_uid": uid, "slot": "artifact1" }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "надеть артефакт");
    let seq = c
        .send(
            "cmd/craft.recipes",
            json!({ "profession": "blacksmith", "station": "anvil" }),
        )
        .await;
    let after = chance(&c.ack(seq).await);
    // Статичные 25 %; Палента ×1.5 даёт 37.5 %.
    let expected = before * 1.5;
    assert!(
        (after - expected).abs() < 1e-9,
        "Палента ×1.5: {before} → {after}"
    );
}
