//! Руны: срабатывание, заряды, подписи параметров сокетов (M18).
use crate::consts::{
    EFFECT_BLEED, EFFECT_BURN, EFFECT_POISON, EFFECT_ROOT, EFFECT_STUN, ITEM_TYPE_GEM,
};

const PERCENT_DIVISOR: f64 = 100.0;

/// M18/F58d (ADR-012 §5): сработал ли авто-приём руны — `chance`
/// (0..1 из контента `stats.chance`) против броска `roll` [0,1).
/// Чистая функция: детерминирована юнит-тестами, бросок — снаружи.
pub fn rune_proc_roll(chance: f64, roll: f64) -> bool {
    chance > 0.0 && roll < chance
}

/// M18/F58f: русские названия параметров для серверных строк (§8:
/// сервер — истина; дубль клиентского `param_label`, но строки формирует
/// сервер при инкрустации).
fn param_title(id: &str) -> &str {
    match id {
        "accuracy" => "Точность",
        "crit_chance" => "Крит. шанс",
        "crit_damage" => "Крит. урон",
        "armor" => "Броня",
        "dodge" => "Уклон",
        "damage" => "Урон",
        other => other,
    }
}

/// M18/F58f: русские названия атрибутов для самоцветов (по именам
/// контента: «Кровавик» и т.д.).
fn attr_title(id: &str) -> &str {
    match id {
        "str" => "Сила",
        "dex" => "Ловкость",
        "vit" => "Стойкость",
        "int" => "Разум",
        other => other,
    }
}

/// M18/F58f (ADR-012): подробности занятого слота — что даёт вставка
/// (строки для окна информации; сервер формирует при инкрустации,
/// §8 — сервер-истина). `item_type` — `rune`|`gem` (тип вставки),
/// `stats` — параметры определения.
pub fn slot_detail_lines(item_type: &str, stats: &serde_json::Value) -> Vec<String> {
    let mut lines = Vec::new();
    if item_type == "rune_word" {
        if let Some(n) = stats.get("sockets").and_then(|v| v.as_i64()) {
            lines.push(format!("занимает {n} сокета"));
        }
    }
    if item_type == ITEM_TYPE_GEM {
        // Самоцвет: атрибут из контента (str/dex/vit/int + value).
        if let (Some(attr), Some(value)) = (
            stats.get("attr").and_then(|v| v.as_str()),
            stats.get("value").and_then(|v| v.as_i64()),
        ) {
            lines.push(format!("+{value} {}", attr_title(attr)));
        }
        if let (Some(param), Some(value)) = (
            stats.get("param").and_then(|v| v.as_str()),
            stats.get("value").and_then(|v| v.as_i64()),
        ) {
            lines.push(format!("+{value} {}", param_title(param)));
        }
        return lines;
    }
    // M102: пассивные бонусы, шанс/цена прока, бафф на себя и эффект.
    if let Some(bonuses) = stats.get("bonuses").and_then(|v| v.as_array()) {
        for bonus in bonuses {
            let param = bonus.get("param").and_then(|v| v.as_str()).unwrap_or("");
            let value = bonus.get("value").and_then(|v| v.as_i64()).unwrap_or(0);
            let pct = if bonus.get("pct").and_then(|v| v.as_bool()).unwrap_or(false) {
                "%"
            } else {
                ""
            };
            lines.push(format!("+{value}{pct} {}", param_title(param)));
        }
    }
    if let Some(damage) = stats.get("damage").and_then(|v| v.as_i64()) {
        if damage > 0 {
            lines.push(format!("+{damage} к урону"));
        }
    }
    if let Some(chance) = stats.get("chance").and_then(|v| v.as_f64()) {
        if chance > 0.0 {
            lines.push(format!(
                "шанс приёма {}%",
                (chance * PERCENT_DIVISOR).round()
            ));
        }
    }
    if let Some(buff) = stats.get("buff").and_then(|v| v.as_object()) {
        let duration = buff.get("duration_s").and_then(|v| v.as_i64()).unwrap_or(0);
        let stacks = buff.get("max_stacks").and_then(|v| v.as_i64()).unwrap_or(1);
        let rows: Vec<String> = match buff.get("effects").and_then(|e| e.as_array()) {
            Some(effects) => effects
                .iter()
                .map(|e| {
                    let param = e.get("param").and_then(|v| v.as_str()).unwrap_or("");
                    let value = e.get("value").and_then(|v| v.as_i64()).unwrap_or(0);
                    let pct = if e.get("pct").and_then(|v| v.as_bool()).unwrap_or(false) {
                        "%"
                    } else {
                        ""
                    };
                    format!("+{value}{pct} {}", param_title(param))
                })
                .collect(),
            None => {
                let param = buff.get("param").and_then(|v| v.as_str()).unwrap_or("");
                let value = buff.get("value").and_then(|v| v.as_i64()).unwrap_or(0);
                vec![format!("+{value} {}", param_title(param))]
            }
        };
        lines.push(format!(
            "на себя {} на {duration} с, до {stacks} стак{}",
            rows.join(", "),
            if stacks == 1 { "а" } else { "ов" }
        ));
    }
    if let Some(effect) = stats.get("effect").and_then(|v| v.as_object()) {
        let kind = effect.get("kind").and_then(|v| v.as_str()).unwrap_or("");
        let duration = effect
            .get("duration_s")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        match kind {
            EFFECT_BLEED => {
                let dps = effect.get("value").and_then(|v| v.as_i64()).unwrap_or(0);
                lines.push(format!("кровотечение: {dps}/сек, {duration} с"));
            }
            EFFECT_BURN | EFFECT_POISON => {
                let value = effect.get("value").and_then(|v| v.as_i64()).unwrap_or(0);
                let period = effect.get("period_s").and_then(|v| v.as_i64()).unwrap_or(1);
                let title = if kind == EFFECT_POISON {
                    "яд"
                } else {
                    "горение"
                };
                lines.push(format!("{title}: {value} каждые {period} с, {duration} с"));
            }
            EFFECT_STUN => lines.push(format!("оглушение на {duration} с")),
            EFFECT_ROOT => lines.push(format!("опутывание на {duration} с")),
            _ => {}
        }
    }
    if let Some(cost) = stats.get("cost").and_then(|v| v.as_i64()) {
        lines.push(format!("трата {cost} рунной энергии"));
    }

    lines
}

/// M102: затрата рунной энергии за прок/каст (`stats.cost`, 1..8).
/// Одна точка чтения для авто-приёма и каста.
pub fn rune_energy_cost(stats: &serde_json::Value) -> i64 {
    stats
        .get("cost")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(1)
        .max(1)
}
