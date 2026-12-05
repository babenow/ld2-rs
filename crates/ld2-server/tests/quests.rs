//! Квесты (ФР-12, M12.6): журнал, принятие → прогресс от убийств →
//! сдача с наградой (XP в пул + предметы), бросок, персистентность.

mod common;

use common::in_world;
use serde_json::json;

/// Начислить золото (обучение у тренера платное — M21).
async fn give_gold(c: &mut ld2_test_kit::WsClient, amount: i64) {
    let seq = c
        .send(
            "cmd/chat.send",
            json!({ "channel": "system", "text": format!("/scenario gold {amount}") }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok");
}

/// Выставить состояние квеста напрямую (цели «сделаны» — SQL).
async fn set_quest_state(db_url: &str, char_id: &str, quest: &str, state: &str) {
    let cfg = common::test_config(db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    sqlx::query(
        "INSERT INTO character_quests (character_id, quest_id, state, progress) \
         VALUES ($1, $2, $3, '[]') \
         ON CONFLICT (character_id, quest_id) DO UPDATE SET state = $3",
    )
    .bind(char_id)
    .bind(quest)
    .bind(state)
    .execute(&pool)
    .await
    .expect("состояние квеста");
    pool.close().await;
}

/// Установить уровень профессии (граница ранга награды — M21).
async fn set_prof_level(db_url: &str, char_id: &str, profession: &str, level: i32) {
    let cfg = common::test_config(db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    sqlx::query(
        "UPDATE character_professions SET level = $1 \
         WHERE character_id = $2 AND profession_id = $3",
    )
    .bind(level)
    .bind(char_id)
    .bind(profession)
    .execute(&pool)
    .await
    .expect("уровень профессии");
    pool.close().await;
}

#[tokio::test]
async fn quest_accept_progress_turn_in_flow() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let ws = common::start_ws_server(&db_url).await;
    let (mut c, _login, char_id) = in_world(&ws).await;

    // M21: награда квеста — «+1 ранг Снятия шкур»: профессия
    // изучена заранее (иначе сдача блокируется с понятной ошибкой).
    give_gold(&mut c, 1000).await;
    let seq = c
        .send("cmd/craft.learn", json!({ "profession_id": "skinning" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "learn skinning");
    c.wait_event("evt/craft/profession").await;
    // Граница ранга (уровень50) — условие награды (M21).
    set_prof_level(&db_url, &char_id, "skinning", 50).await;

    // Журнал: квест доступен (не взят).
    let seq = c.send("cmd/quest.list", json!({})).await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "журнал: {ack}");
    let quests = ack["payload"]["quests"].as_array().expect("quests");
    assert!(!quests.is_empty(), "контент квестов: {quests:?}");
    let wolf = quests
        .iter()
        .find(|q| q["id"] == "q_wolf_hunt")
        .expect("q_wolf_hunt")
        .clone();
    assert_eq!(wolf["state"], "available");
    assert_eq!(wolf["goals"][0]["cur"], 0, "прогресс нулевой");
    assert_eq!(wolf["reward_preview"]["xp"], 100);

    // Принять → active.
    let seq = c
        .send("cmd/quest.accept", json!({ "quest_id": "q_wolf_hunt" }))
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "принять: {ack}");
    assert_eq!(ack["payload"]["quest"]["state"], "active");
    let updated = c.wait_event("evt/quest/updated").await;
    assert_eq!(acked_state(&updated), "active");

    // Повторное принятие → отказ.
    let seq = c
        .send("cmd/quest.accept", json!({ "quest_id": "q_wolf_hunt" }))
        .await;
    let ack = c.ack(seq).await;
    assert_ne!(ack["result"], "ok", "двойное принятие: {ack}");

    // Сдать раньше времени → отказ.
    let seq = c
        .send("cmd/quest.turn_in", json!({ "quest_id": "q_wolf_hunt" }))
        .await;
    let ack = c.ack(seq).await;
    assert_ne!(ack["result"], "ok", "сдача без целей: {ack}");

    // Убийство волка → прогресс цели.
    let seq = c
        .send("cmd/location.move", json!({ "exit_id": "e_north" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "в лес");
    let seq = c
        .send("cmd/combat.attack", json!({ "target_id": "m_3" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "атака");
    let quest_evt = c
        .wait(|v| v["type"] == "evt/quest/updated" || v["type"] == "evt/quest/progress")
        .await;
    assert_eq!(
        quest_evt["payload"]["quest"]["state"], "turn_in",
        "цель выполнена: {quest_evt}"
    );
    assert_eq!(quest_evt["payload"]["quest"]["goals"][0]["cur"], 1);

    // Сдать: награда — опыт персонажа + предметы (M96).
    let seq = c
        .send("cmd/quest.turn_in", json!({ "quest_id": "q_wolf_hunt" }))
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "сдача: {ack}");
    assert_eq!(ack["payload"]["quest"]["state"], "done");
    c.wait_event("evt/quest/updated").await;

    // Опыт персонажа вырос на 100 (награда), зелье в инвентаре.
    let seq = c
        .send("cmd/state.resync", json!({ "last_state_version": 1 }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok");
    let snap = c.wait_event("evt/state/snapshot").await;
    let total = snap["payload"]["char"]["total_xp"].as_i64().unwrap_or(0);
    assert!(total >= 100, "награда опыта персонажа: {total}");
    assert!(
        snap["payload"]["char"]["xp_points"].as_i64().unwrap_or(0) >= 1,
        "M96: за новый уровень — очко опыта"
    );
    let inv = snap["payload"]["char"]["inventory"]
        .as_array()
        .expect("инвентарь");
    assert!(
        inv.iter().any(|i| i["type"] == "potion"),
        "награда-предмет в инвентаре: {inv:?}"
    );

    // Сданный квест нельзя бросить.
    let seq = c
        .send("cmd/quest.abandon", json!({ "quest_id": "q_wolf_hunt" }))
        .await;
    let ack = c.ack(seq).await;
    assert_ne!(ack["result"], "ok", "бросок завершённого: {ack}");
}

#[tokio::test]
async fn quest_abandon_resets_to_available() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let ws = common::start_ws_server(&db_url).await;
    let (mut c, _login, _char) = in_world(&ws).await;

    let seq = c
        .send("cmd/quest.accept", json!({ "quest_id": "q_wolf_hunt" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok");
    c.wait_event("evt/quest/updated").await;

    let seq = c
        .send("cmd/quest.abandon", json!({ "quest_id": "q_wolf_hunt" }))
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "бросок: {ack}");
    assert_eq!(ack["payload"]["quest"]["state"], "available");
    c.wait_event("evt/quest/updated").await;

    // Можно принять заново.
    let seq = c
        .send("cmd/quest.accept", json!({ "quest_id": "q_wolf_hunt" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "повторное принятие");

    // Неизвестный квест → отказ.
    let seq = c
        .send("cmd/quest.accept", json!({ "quest_id": "q_nope" }))
        .await;
    let ack = c.ack(seq).await;
    assert_ne!(ack["result"], "ok", "нет квеста: {ack}");
}

#[tokio::test]
async fn quest_state_survives_restart() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let ws = common::start_ws_server(&db_url).await;
    let (mut c, login, _char) = in_world(&ws).await;

    let seq = c
        .send("cmd/quest.accept", json!({ "quest_id": "q_wolf_hunt" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok");
    c.wait_event("evt/quest/updated").await;
    drop(c);

    // Рестарт: принятый квест переживает (D27) — в снапшоте active.
    let ws2 = common::start_ws_server(&db_url).await;
    let mut c2 = ld2_test_kit::WsClient::connect(&ws2).await;
    let seq = c2
        .send(
            "cmd/auth.login",
            json!({ "login": login, "password": "longenough1" }),
        )
        .await;
    assert_eq!(c2.ack(seq).await["result"], "ok");
    c2.wait_event("evt/session.start").await;
    let seq = c2
        .send("cmd/state.resync", json!({ "last_state_version": 1 }))
        .await;
    assert_eq!(c2.ack(seq).await["result"], "ok");
    let snap = c2.wait_event("evt/state/snapshot").await;
    let quests = snap["payload"]["char"]["quests"]
        .as_array()
        .expect("quests");
    let wolf = quests
        .iter()
        .find(|q| q["id"] == "q_wolf_hunt")
        .expect("квест в снапшоте")
        .clone();
    assert_eq!(wolf["state"], "active", "состояние пережило рестарт");
}

fn acked_state(evt: &serde_json::Value) -> &str {
    evt["payload"]["quest"]["state"].as_str().unwrap_or("")
}

/// M18/F36: лимит текущих квестов — из конфига сервера (§5
/// `quests.max_active`): при лимите 1 повторное принятие →
/// `E_QUEST_LIMIT`; бросок освобождает слот → можно снова.
#[tokio::test]
async fn quest_limit_from_config_rejects_and_recovers() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let addr = common::start_server_with(&db_url, |cfg| {
        cfg.gameplay.quests.max_active = 1;
    })
    .await;
    let ws = format!("ws://{addr}/ws");

    // Регистрация: session.start несёт лимит клиенту (§5, DoD).
    let login = ld2_test_kit::checks::unique_login();
    let mut c = ld2_test_kit::WsClient::connect(&ws).await;
    let seq = c
        .send(
            "cmd/auth.register",
            json!({
                "login": login,
                "password": "longenough1",
                "email": ld2_test_kit::checks::unique_email()
            }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok");
    let start = c.wait_event("evt/session.start").await;
    assert_eq!(
        start["payload"]["quests"]["max_active"], 1,
        "лимит из конфига в session.start: {start}"
    );

    // Персонаж и вход в мир.
    let name = format!(
        "Лимит_{:x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("время монотонно")
            .as_nanos()
    );
    let seq = c
        .send(
            "cmd/char.create",
            json!({ "name": name, "profile": "warrior" }),
        )
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "создание: {ack}");
    let char_id = ack["payload"]["character"]["id"]
        .as_str()
        .expect("id")
        .to_string();
    let seq = c
        .send("cmd/char.select", json!({ "char_id": char_id }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "выбор");
    c.wait_event("evt/state/snapshot").await;

    // Лимит 1: первый квест занимает слот.
    let seq = c
        .send("cmd/quest.accept", json!({ "quest_id": "q_wolf_hunt" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "первый принят");
    c.wait_event("evt/quest/updated").await;

    // 1/1 — повторное принятие упирается в лимит (гейт раньше
    // проверки «уже взят»).
    let seq = c
        .send("cmd/quest.accept", json!({ "quest_id": "q_wolf_hunt" }))
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(
        ack["error"]["code"], "E_QUEST_LIMIT",
        "лимит достигнут: {ack}"
    );

    // Бросок освобождает слот → снова можно.
    let seq = c
        .send("cmd/quest.abandon", json!({ "quest_id": "q_wolf_hunt" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "бросок");
    c.wait_event("evt/quest/updated").await;
    let seq = c
        .send("cmd/quest.accept", json!({ "quest_id": "q_wolf_hunt" }))
        .await;
    assert_eq!(
        c.ack(seq).await["result"],
        "ok",
        "слот свободен → снова можно"
    );
}

/// M96: сдача сообщает опыт персонажа в ack и событии и прикладывает
/// свежий лист (иначе HUD не видит прибавку); снапшот несёт поручения.
/// M97-fix: 20 руды одним стаком — цель `collect` квеста «Заказ Палетна».
async fn give_ore_stack(db_url: &str, char_id: &str, qty: i64) {
    let cfg = common::test_config(db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    sqlx::query(
        "INSERT INTO items (character_id, def_id, qty, container) \
         VALUES ($1, 'ore_copper', $2, 'backpack')",
    )
    .bind(char_id)
    .bind(qty)
    .execute(&pool)
    .await
    .expect("руда");
    pool.close().await;
}

#[tokio::test]
async fn turn_in_reports_xp_and_snapshot_orders() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let ws = common::start_ws_server(&db_url).await;
    let (mut c, _login, char_id) = in_world(&ws).await;

    // Награда q_wolf_hunt — ранг «Снятия шкур»: профессия изучена и
    // уровень на границе ранга (иначе сдача законно блокируется).
    give_gold(&mut c, 1000).await;
    let seq = c
        .send("cmd/craft.learn", json!({ "profession_id": "skinning" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "learn skinning");
    c.wait_event("evt/craft/profession").await;
    set_prof_level(&db_url, &char_id, "skinning", 50).await;

    set_quest_state(&db_url, &char_id, "q_wolf_hunt", "turn_in").await;
    let seq = c
        .send("cmd/quest.turn_in", json!({ "quest_id": "q_wolf_hunt" }))
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "сдача: {ack}");
    let xp = ack["payload"]["xp"].as_i64().unwrap_or(-1);
    assert_eq!(xp, 100, "опыт в ack: {ack}");
    let updated = c.wait_event("evt/quest/updated").await;
    assert_eq!(
        updated["payload"]["xp"].as_i64().unwrap_or(-1),
        100,
        "опыт в событии: {updated}"
    );
    // M96-фикс: вместе с событием идёт свежий лист персонажа — HUD
    // обновляет шкалу опыта, не дожидаясь полного resync.
    let ch = &updated["payload"]["char"];
    assert_eq!(ch["total_xp"].as_i64(), Some(100), "лист: {updated}");
    assert_eq!(ch["level"], 2, "уровень в листе: {updated}");
    assert_eq!(ch["xp_points"].as_i64(), Some(1), "очко опыта: {updated}");
    let up = c.wait_event("evt/char/level_up").await;
    assert_eq!(up["payload"]["level"], 2, "уровень за 100 XP: {up}");
    assert_eq!(up["payload"]["xp_points"], 1, "очко опыта за уровень");
    assert_eq!(
        up["payload"]["talent_points"], 0,
        "M97: таланты начисляются только с 10 уровня"
    );

    // Активное поручение — строка кулдауна (`reason = unlock`).
    let cfg = common::test_config(&db_url, |_| {});
    let db = ld2_server::db::pool(&cfg.database).await.expect("pool");
    sqlx::query(
        "INSERT INTO quest_cooldowns (quest_id, until, char_id, updated_at, reason) \
         VALUES ('q_lock_return', now() + interval '30 minutes', NULL, now(), 'unlock') \
         ON CONFLICT (quest_id) DO UPDATE SET until = now() + interval '30 minutes', \
         char_id = NULL, updated_at = now(), reason = 'unlock'",
    )
    .execute(&db)
    .await
    .expect("кулдаун поручения");
    db.close().await;

    let seq = c
        .send("cmd/state.resync", json!({ "last_state_version": 1 }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok");
    let snap = c.wait_event("evt/state/snapshot").await;
    let orders = snap["payload"]["orders"].as_array().expect("orders");
    assert!(
        orders
            .iter()
            .any(|o| o["quest_id"] == "q_lock_return" && o["title"] == "Починка замка"),
        "поручение в снапшоте: {orders:?}"
    );
}

#[tokio::test]
async fn turn_in_takes_quest_items_before_ack_as_loss() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let ws = common::start_ws_server(&db_url).await;
    let (mut c, _login, char_id) = in_world(&ws).await;
    // Награда q_palent_ore — опыт кузнеца: профессия должна быть изучена.
    give_gold(&mut c, 1000).await;
    let seq = c
        .send("cmd/craft.learn", json!({ "profession_id": "blacksmith" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "learn blacksmith");
    c.wait_event("evt/craft/profession").await;
    give_ore_stack(&db_url, &char_id, 20).await;
    set_quest_state(&db_url, &char_id, "q_palent_ore", "turn_in").await;

    let seq = c
        .send("cmd/quest.turn_in", json!({ "quest_id": "q_palent_ore" }))
        .await;
    // M97-fix: события списания предметов идут ДО ack со свежим снапшотом
    // — клиент находит имя в ещё актуальном рюкзаке; причина `quest` даёт
    // журнал «Вы потеряли …» вместо «Вы использовали <uid>».
    let mut removed = None;
    let ack = loop {
        let env = c.recv_json().await;
        if env["type"] == "evt/item/removed" {
            removed.get_or_insert(env.clone());
        }
        if env["type"] == "ack" && env["seq"] == seq {
            break env;
        }
    };
    assert_eq!(ack["result"], "ok", "сдача: {ack}");
    let removed = removed.expect("событие удаления руды");
    assert_eq!(removed["payload"]["reason"], "quest", "{removed}");
}
