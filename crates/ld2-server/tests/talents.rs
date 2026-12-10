//! M97: деревья талантов — очки, изучение, ярусы, сброс.

mod common;

use serde_json::json;

/// Подготовить персонажа: 10 уровень и очки талантов.
async fn set_level(db_url: &str, char_id: &str, level: i64, points: i64) {
    let cfg = common::test_config(db_url, |_| {});
    let pool = ld2_server::db::pool(&cfg.database).await.expect("pool");
    // Порог уровня L: 50·(L−1)·L·(L+1)/3 (a=50,b=50,c=0).
    let total_xp = 50 * (level - 1) * level * (level + 1) / 3;
    sqlx::query("UPDATE characters SET total_xp = $1, talent_points = $2 WHERE id = $3")
        .bind(total_xp)
        .bind(points)
        .bind(char_id)
        .execute(&pool)
        .await
        .expect("level");
    pool.close().await;
}

#[tokio::test]
async fn warrior_learns_talents_and_tier_gates() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let ws = common::start_ws_server(&db_url).await;
    let (mut c, _login, char_id) = common::in_world(&ws).await;

    // 10 уровень, 2 очка.
    set_level(&db_url, &char_id, 10, 2).await;
    let before = learn_talent(&mut c, "war_arms_power").await;
    let ch = &before["payload"]["char"];
    assert_eq!(ch["level"], 10, "уровень пересчитан по total_xp: {ch}");
    assert_eq!(ch["talent_points"], 1);
    assert_eq!(ch["talents"][0]["id"], "war_arms_power");
    assert_eq!(ch["talents"][0]["rank"], 1);
    // Эффект (damage +2 %) применён к производным.
    assert!(
        ch["derived"]["damage_max"].as_i64().unwrap_or(0) > 0,
        "урон посчитан"
    );

    // M97: снапшот с каталогом талантов обязан влезать в лимит фрейма
    // (регрессия 65919 > 65536 B: вход в игру падал на state.resync).
    let seq = c
        .send("cmd/state.resync", json!({ "last_state_version": 1 }))
        .await;
    assert_eq!(c.ack(seq).await["result"], "ok");
    let snap = c.wait_event("evt/state/snapshot").await;
    let size = serde_json::to_vec(&snap)
        .expect("снапшот сериализуется")
        .len();
    assert!(
        size < ld2_protocol::MAX_MESSAGE_BYTES,
        "снапшот {size} B не влезает в лимит {} B",
        ld2_protocol::MAX_MESSAGE_BYTES
    );

    // Второй ранг — очков не остаётся.
    let second = learn_talent(&mut c, "war_arms_power").await;
    assert_eq!(second["payload"]["char"]["talent_points"], 0);
    assert_eq!(second["payload"]["char"]["talents"][0]["rank"], 2);

    // Очков нет → ошибка.
    let seq = c
        .send("cmd/talent.learn", json!({ "talent_id": "war_arms_power" }))
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "error");
    assert_eq!(ack["error"]["code"], "E_XP_POINTS", "{ack}");

    // Ярус 3 требует 11 очков в дереве: даём 5 очков, вложено 2 → отказ.
    set_level(&db_url, &char_id, 10, 5).await;
    let seq = c
        .send(
            "cmd/talent.learn",
            json!({ "talent_id": "war_arms_precision" }),
        )
        .await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "error");
    assert_eq!(ack["error"]["code"], "E_REQUIREMENT_ATTR", "{ack}");
    assert!(
        ack["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("очков"),
        "{ack}"
    );

    // Талант другого класса — отказ.
    let seq = c
        .send("cmd/talent.learn", json!({ "talent_id": "mag_fire_power" }))
        .await;
    assert_eq!(c.ack(seq).await["error"]["code"], "E_REQUIREMENT_ATTR");

    // Сброс: пусто, очки по уровню (10 → 1).
    let seq = c.send("cmd/talent.reset", json!({})).await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "{ack}");
    let ch = &ack["payload"]["char"];
    assert_eq!(ch["talents"].as_array().map(|a| a.len()), Some(0));
    assert_eq!(ch["talent_points"], 1);
}

/// Изучить талант и вернуть ack (при успехе).
async fn learn_talent(c: &mut ld2_test_kit::WsClient, id: &str) -> serde_json::Value {
    let seq = c.send("cmd/talent.learn", json!({ "talent_id": id })).await;
    let ack = c.ack(seq).await;
    assert_eq!(ack["result"], "ok", "{id}: {ack}");
    ack
}

/// M110: экономика очков — на 60 уровне (51 очко) полностью выучивается
/// одна ветка (41 очко) и ~25% второй (10 очков), и не больше.
#[tokio::test]
async fn max_level_learns_one_tree_and_quarter_of_second() {
    let Some(db_url) = common::test_url() else {
        eprintln!("пропуск: LD2_TEST_DATABASE_URL не задан");
        return;
    };
    let ws = common::start_ws_server(&db_url).await;
    let (mut c, _login, char_id) = common::in_world(&ws).await;
    set_level(&db_url, &char_id, 60, 51).await;

    // Ветка «Оружие» целиком: 12 талантов, 41 очко.
    let arms = [
        ("war_arms_power", 5),
        ("war_arms_sharpen", 3),
        ("war_arms_execute", 1),
        ("war_arms_rend", 2),
        ("war_arms_precision", 3),
        ("war_arms_stance", 5),
        ("war_arms_bleed", 1),
        ("war_arms_bloodlust", 5),
        ("war_arms_bladestorm", 3),
        ("war_arms_battlefury", 3),
        ("war_arms_mastery", 5),
        ("war_arms_blademaster", 5),
    ];
    let mut last = None;
    for (id, ranks) in arms {
        for _ in 0..ranks {
            last = Some(learn_talent(&mut c, id).await);
        }
    }
    assert_eq!(
        last.as_ref().expect("ветка выучена")["payload"]["char"]["talent_points"],
        10,
        "после полной ветки остаётся 10 очков (51 − 41)"
    );

    // Четверть второй ветки: ярус 1 (8) + по одному в ярус 2 (2) = 10.
    let protection = [
        ("war_protection_armor", 5),
        ("war_protection_toughness", 3),
        ("war_protection_bulwark", 1),
        ("war_protection_reflect", 1),
    ];
    for (id, ranks) in protection {
        for _ in 0..ranks {
            last = Some(learn_talent(&mut c, id).await);
        }
    }
    assert_eq!(
        last.as_ref().expect("вторая ветка на четверть")["payload"]["char"]["talent_points"],
        0,
        "10 из 41 очков второй ветки ≈ 25%"
    );
}
