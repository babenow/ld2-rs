//! M18/F58d (ADR-012 §5): авто-приёмы рун — шанс/урон/бафф и эффекты
//! на мобах (кровотечение/стан/корни).
//!
//! Отдельный бинарь с **временным контентом** (chance/buff/effect у
//! rune_fire): тестовые бинари cargo запускает последовательно, а внутри
//! бинара оба теста используют одинаковый контент → сид в общую БД
//! идемпотентен и не конфликтует с основными тестами (гонка сидов
//! `item_defs` была причиной флейков при параллельном запуске).

mod common;

use common::in_world_profile;
use ld2_test_kit::WsClient;
use serde_json::json;
use std::path::PathBuf;

/// Выдача предмета через dev-команду (как в magic.rs).
async fn give(c: &mut WsClient, def_id: &str) -> String {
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

/// Временный каталог контента: rune_fire получает шанс 1.0, бафф
/// точности и кровотечение; волку поднят HP, чтобы не пал от одного
/// удара (DoT должен успеть тикнуть). Оба теста бинара используют
/// **идентичный** контент — сиды параллельных тестов безвредны.
fn temp_content() -> PathBuf {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../content");
    let tmp = std::env::temp_dir().join(format!(
        "ld2-rune-effects-{}-{}",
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
    let items_path = tmp.join("items.json");
    let mut items: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&items_path).expect("items.json"))
            .expect("parse items");
    let rune = items["items"]
        .as_array_mut()
        .expect("items")
        .iter_mut()
        .find(|i| i["id"] == "rune_fire")
        .expect("rune_fire");
    rune["stats"]["chance"] = json!(1.0); // гарантированное срабатывание
    rune["stats"]["buff"] = json!({
        "title": "Руна огня",
        "duration_s": 60,
        "max_stacks": 3,
        "effects": [{ "param": "accuracy", "value": 5 }]
    });
    rune["stats"]["effect"] =
        json!({ "kind": "poison", "value": 10, "period_s": 3, "duration_s": 30 });
    std::fs::write(
        &items_path,
        serde_json::to_string_pretty(&items).expect("ser"),
    )
    .expect("write items");
    // Волк (18 hp) пал бы от базы 6 + руны 12 за первый удар — DoT не
    // успел бы тикнуть; поднимаем HP в временной копии контента.
    let loc_path = tmp.join("locations.json");
    let mut locs: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&loc_path).expect("locations.json"))
            .expect("parse locations");
    for loc in locs["locations"].as_array_mut().expect("locations") {
        for e in loc["entities"]
            .as_array_mut()
            .map(Vec::as_mut)
            .unwrap_or(&mut Vec::new())
        {
            if e["id"] == "m_3" {
                e["hp"] = json!({ "cur": 40, "max": 40 });
            }
        }
    }
    std::fs::write(&loc_path, serde_json::to_string_pretty(&locs).expect("ser"))
        .expect("write locations");
    tmp
}

/// Экипировать посох с руной (кэш рун собирается при экипировке).
async fn equip_rune_staff(c: &mut WsClient) -> String {
    let staff_uid = give(c, "staff_apprentice").await;
    let rune_uid = give(c, "rune_fire").await;
    let seq = c
        .send(
            "cmd/socket.insert",
            json!({ "staff_uid": staff_uid, "socket_index": 0, "rune_uid": rune_uid }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "инкрустация");
    let seq = c
        .send(
            "cmd/item.equip",
            json!({ "item_uid": staff_uid, "slot": "main_hand" }),
        )
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "экипировка");
    staff_uid
}

/// M18/F58d: авто-приём — урон по контенту, бафф наложен, заряды
/// израсходованы (БД+патч), кэш синхронизирован со вторым ударом.
#[tokio::test]
async fn rune_auto_proc_fires_damage_spends_and_buffs() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let tmp = temp_content();
    let ws = format!(
        "ws://{}/ws",
        common::start_server_with(&db_url, |cfg| {
            cfg.world.content_dir = tmp.clone();
            cfg.gameplay.magic.mana.rune_cost = 1;
        })
        .await
    );
    let (mut c, _login, _char) = in_world_profile(&ws, "mage").await;

    let _staff_uid = equip_rune_staff(&mut c).await;

    let seq = c
        .send("cmd/location.move", json!({ "exit_id": "e_north" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "переход");
    let seq = c
        .send("cmd/combat.attack", json!({ "target_id": "m_3" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "атака");

    // Один проход: рунный hit + патч энергии + бафф-замена (порядок в
    // пределах тика не гарантирован); хвост — второй удар либо конец боя.
    let mut rune_hit: Option<serde_json::Value> = None;
    let mut buffs: Option<serde_json::Value> = None;
    let mut energy: Option<serde_json::Value> = None;
    let mut energy2: Option<serde_json::Value> = None;
    let mut after: Option<serde_json::Value> = None;
    while rune_hit.is_none()
        || buffs.is_none()
        || energy.is_none()
        || (energy2.is_none() && after.is_none())
    {
        let v = c.recv_json().await;
        match v["type"].as_str() {
            Some("evt/combat/hit") if rune_hit.is_none() && v["payload"]["kind"] == "rune" => {
                rune_hit = Some(v)
            }
            Some("evt/char/buffs")
                if buffs.is_none()
                    && !v["payload"]["buffs"]
                        .as_array()
                        .is_none_or(|a| a.is_empty()) =>
            {
                buffs = Some(v)
            }
            Some("evt/char/stats")
                if energy.is_none() && v["payload"]["patch"]["rune_energy"].is_i64() =>
            {
                energy = Some(v)
            }
            Some("evt/char/stats")
                if energy.is_some()
                    && energy2.is_none()
                    && v["payload"]["patch"]["rune_energy"].as_i64() == Some(2) =>
            {
                energy2 = Some(v.clone())
            }
            Some("evt/combat/end") | Some("evt/corpse/created") if after.is_none() => {
                after = Some(v.clone())
            }
            _ => {}
        }
    }

    // Рунный урон из контента (12).
    let hit = rune_hit.expect("рунный hit");
    assert_eq!(
        hit["payload"]["amount"].as_i64(),
        Some(12),
        "урон руны огня из контента: {hit}"
    );

    // Бафф наложен → полная замена списка.
    let buffs = buffs.expect("evt/char/buffs");
    let list = buffs["payload"]["buffs"].as_array().expect("buffs");
    assert_eq!(list.len(), 1, "бафф наложен: {buffs}");
    assert_eq!(
        list[0]["kind"], "rune_fire:accuracy",
        "ключ — руна:параметр"
    );
    assert_eq!(list[0]["title"], "Руна Лок");
    assert_eq!(list[0]["stacks"], 1);
    assert!(
        list[0]["expires_at"].as_i64().unwrap_or(0) > ld2_server::time::now_epoch(),
        "срок в будущем: {buffs}"
    );

    // Энергия: 8 → 5 после прока (cost 3).
    let energy = energy.expect("патч энергии");
    assert_eq!(energy["payload"]["patch"]["rune_energy"].as_i64(), Some(5));

    if let Some(e2) = energy2 {
        assert_eq!(e2["payload"]["patch"]["rune_energy"].as_i64(), Some(2));
    } else {
        let end = after.expect("2-й удар либо конец боя");
        assert!(
            matches!(
                end["type"].as_str(),
                Some("evt/combat/end") | Some("evt/corpse/created")
            ),
            "конец боя: {end}"
        );
    }

    let _ = c.send("cmd/combat.stop", json!({})).await;
    drop(c);
    let _ = std::fs::remove_dir_all(&tmp);
}

/// M102: эффект руны на моба — яд (природа, DoT раз в 3 с).
#[tokio::test]
async fn rune_poison_effect_ticks_on_mob() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let tmp = temp_content();
    let ws = format!(
        "ws://{}/ws",
        common::start_server_with(&db_url, |cfg| {
            cfg.world.content_dir = tmp.clone();
        })
        .await
    );
    let (mut c, _login, _char) = in_world_profile(&ws, "mage").await;

    let _staff_uid = equip_rune_staff(&mut c).await;

    let seq = c
        .send("cmd/location.move", json!({ "exit_id": "e_north" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "переход");
    let seq = c
        .send("cmd/combat.attack", json!({ "target_id": "m_3" }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok", "атака");

    // Первый тик яда — через 3 секунды после срабатывания; волк жив
    // (40 hp), удары по 18 не добивают мгновенно.
    let dot = c
        .wait(|v| {
            v["type"] == "evt/combat/hit"
                && v["payload"]["target"] == "m_3"
                && v["payload"]["text"]
                    .as_str()
                    .is_some_and(|t| t.contains("отравлен"))
        })
        .await;
    assert_eq!(
        dot["payload"]["amount"].as_i64(),
        Some(10),
        "урон яда из контента: {dot}"
    );

    let _ = c.send("cmd/combat.stop", json!({})).await;
    drop(c);
    let _ = std::fs::remove_dir_all(&tmp);
}
