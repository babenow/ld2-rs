//! M97: типы деревьев талантов — каталог для окна «Таланты» и изученные ранги.

use serde::{Deserialize, Serialize};

use super::JsonMap;

/// M97: эффект таланта в каталоге дерева (значение на ранг).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TalentEffectState {
    /// Параметр: атрибут (`str`…), `hp`/`mp` или производная
    /// характеристика (`damage`, `crit_chance`, …).
    pub param: String,
    /// Значение за один ранг.
    pub value: i64,
    /// `true` — значение в процентах.
    #[serde(default)]
    pub pct: bool,
    #[serde(flatten, default)]
    pub extra: JsonMap,
}

/// M97: талант в каталоге дерева (для окна «Таланты»).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TalentSnapshot {
    pub id: String,
    pub name: String,
    pub max_rank: u32,
    pub tier: u32,
    /// Сколько очков вложено в дерево, чтобы открыть талант.
    pub requires: u32,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub effects: Vec<TalentEffectState>,
    /// M109: талант даёт активный приём (кнопка на панели действий).
    #[serde(default)]
    pub active: bool,
    #[serde(flatten, default)]
    pub extra: JsonMap,
}

/// M97: дерево талантов профиля (в снапшоте — деревья своего класса).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TalentTreeSnapshot {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub talents: Vec<TalentSnapshot>,
    #[serde(flatten, default)]
    pub extra: JsonMap,
}

/// M109: активный приём класса — доступен на панели действий.
///
/// Открывается рангом базового навыка (`source: "skill"`) или рангом
/// активного таланта (`source: "talent"`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AbilitySnapshot {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// `damage` | `heal` | `stun` | `buff`.
    pub kind: String,
    #[serde(default)]
    pub cost: i64,
    pub cooldown_s: f64,
    #[serde(default)]
    pub damage_mult: f64,
    /// Прибавка к множителю урона за каждый ранг выше первого.
    #[serde(default)]
    pub per_rank_damage: f64,
    #[serde(default)]
    pub heal_pct: i64,
    /// Прибавка к лечению (% HP) за каждый ранг выше первого.
    #[serde(default)]
    pub per_rank_heal: i64,
    #[serde(default)]
    pub buff_pct: i64,
    #[serde(default)]
    pub buff_s: i64,
    #[serde(default)]
    pub stun_chance: i64,
    #[serde(default)]
    pub stun_s: f64,
    /// `skill` — базовый навык, `talent` — активный талант.
    pub source: String,
    /// Текущий ранг источника (навыка или таланта).
    pub rank: u32,
    /// Максимум рангов источника (у навыка — 1).
    pub max_rank: u32,
    #[serde(flatten, default)]
    pub extra: JsonMap,
}

/// M97: изученный талант — id и число рангов.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TalentState {
    pub id: String,
    pub rank: u32,
    #[serde(flatten, default)]
    pub extra: JsonMap,
}
