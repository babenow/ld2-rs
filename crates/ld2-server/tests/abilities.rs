//! M109: активные приёмы навыков и талантов, парное оружие воина.
//!
//! Контент-приёмы (`skills.json → active`) открываются рангом навыка,
//! талантские (`talents.json → active`) — рангом активного таланта.
//! `cmd/skill.use` берёт параметры из контента, а не из `server.toml`.
mod common;

use common::in_world;
use serde_json::json;

/// Выдать предмет dev-сценарием → uid из `evt/item/added`.
async fn give(c: &mut ld2_test_kit::WsClient, def_id: &str) -> String {
    let seq = c
        .send(
            "cmd/chat.send",
            json!({ "channel": "system", "text": format!("/scenario give {def_id}") }),
        )
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "give {def_id}: {ack}");
    let added = c.wait_event("evt/item/added").await;
    added["payload"]["item"]["uid"]
        .as_str()
        .expect("uid предмета")
        .to_string()
}

#[tokio::test]
async fn warrior_starts_with_dual_wield_and_two_one_handed() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let ws = common::start_ws_server(&db_url).await;
    let (mut c, _login, char_id) = in_world(&ws).await;
    let cfg = common::test_config(&db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    let row: Option<(i32,)> = sqlx::query_as(
        "SELECT rank FROM character_skills WHERE character_id = $1 AND skill_id = 'dual_wield'",
    )
    .bind(&char_id)
    .fetch_optional(&pool)
    .await
    .expect("навык");
    assert_eq!(row.map(|r| r.0), Some(1), "воин рождается с парным оружием");

    // Два одноручных меча: правая и левая рука.
    let first = give(&mut c, "sword_knight").await;
    let seq = c
        .send(
            "cmd/item.equip",
            json!({ "item_uid": first, "slot": "main_hand" }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "правый меч");
    let second = give(&mut c, "sword_iron_short").await;
    let seq = c
        .send(
            "cmd/item.equip",
            json!({ "item_uid": second, "slot": "off_hand" }),
        )
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "второй одноручный: {ack}");
    pool.close().await;
}

#[tokio::test]
async fn content_ability_damage_heal_and_talent_active() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let ws = common::start_ws_server(&db_url).await;
    let (mut c, _login, char_id) = in_world(&ws).await;
    let cfg = common::test_config(&db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");

    // Приёмы: активный удар (sword 5), лечение (survival 15).
    common::set_skill(&pool, &char_id, "sword", 0, 5).await;
    common::set_skill(&pool, &char_id, "survival", 0, 15).await;
    ld2_server::db::characters::set_resource(&pool, &char_id, 100, 100)
        .await
        .expect("ресурс");
    ld2_server::db::characters::set_max(&pool, &char_id, 100, 100)
        .await
        .expect("максимумы");
    ld2_server::db::characters::set_hp(&pool, &char_id, 40)
        .await
        .expect("hp");

    // Перечитать снапшот: приёмы открыты навыками.
    let seq = c
        .send("cmd/char.select", json!({ "char_id": char_id }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "выбор персонажа");
    let snap = c.wait_event("evt/state/snapshot").await;
    let abilities = snap["payload"]["char"]["abilities"]
        .as_array()
        .expect("abilities в снапшоте");
    assert!(
        abilities
            .iter()
            .any(|a| a["id"] == "power_strike" && a["source"] == "skill"),
        "power_strike из навыка: {abilities:?}"
    );
    assert!(
        abilities
            .iter()
            .any(|a| a["id"] == "second_wind" && a["kind"] == "heal"),
        "second_wind из навыка: {abilities:?}"
    );

    // Лечение без цели: 10 % максимума → 40 + 10.
    let seq = c
        .send("cmd/skill.use", json!({ "skill_id": "second_wind" }))
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "second_wind: {ack}");
    let stats = c
        .wait(|v| v["type"] == "evt/char/stats" && v["payload"]["patch"]["hp"].is_object())
        .await;
    assert_eq!(
        stats["payload"]["patch"]["hp"]["cur"], 50,
        "лечение: {stats}"
    );

    // Удар по мобу в лесу: контентный множитель ×1.8, кулдаун из контента.
    let seq = c
        .send("cmd/location.move", json!({ "exit_id": "e_north" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "в лес");
    let seq = c
        .send(
            "cmd/skill.use",
            json!({ "skill_id": "power_strike", "target_id": "m_3" }),
        )
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "power_strike: {ack}");
    let cd = c.wait_event("evt/combat/cooldown").await;
    assert_eq!(cd["payload"]["skill_id"], "power_strike");

    // Активный талант: вставка ранга 1 → приём в снапшоте, удар проходит.
    sqlx::query(
        "INSERT INTO character_talents (character_id, talent_id, rank) \
         VALUES ($1, 'war_arms_execute', 1)",
    )
    .bind(&char_id)
    .execute(&pool)
    .await
    .expect("талант");
    let seq = c
        .send("cmd/char.select", json!({ "char_id": char_id }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok");
    let snap = c.wait_event("evt/state/snapshot").await;
    let abilities = snap["payload"]["char"]["abilities"]
        .as_array()
        .expect("abilities");
    assert!(
        abilities
            .iter()
            .any(|a| a["id"] == "war_arms_execute" && a["source"] == "talent"),
        "талантский приём: {abilities:?}"
    );
    let seq = c
        .send(
            "cmd/skill.use",
            json!({ "skill_id": "war_arms_execute", "target_id": "m_3" }),
        )
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "war_arms_execute: {ack}");
    pool.close().await;
}
